mod graph;
mod portable;
use crate::Edge;
use anyhow::{Context, Result, bail, ensure};
pub use graph::Fact;
pub use portable::ProjectData;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use std::{path::Path, time::Duration};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Queued,
    Paused,
    Cancelled,
    Running,
    Review,
    Failed,
    Applied,
    Rejected,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Paused => "paused",
            Self::Cancelled => "cancelled",
            Self::Running => "running",
            Self::Review => "review",
            Self::Failed => "failed",
            Self::Applied => "applied",
            Self::Rejected => "rejected",
        }
    }

    fn from_db(s: String) -> rusqlite::Result<Self> {
        [
            Self::Queued,
            Self::Paused,
            Self::Cancelled,
            Self::Running,
            Self::Review,
            Self::Failed,
            Self::Applied,
            Self::Rejected,
        ]
        .into_iter()
        .find(|state| state.name() == s)
        .ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                2,
                rusqlite::types::Type::Text,
                "Estado desconocido".into(),
            )
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Transition {
    Pause,
    Resume,
    Cancel,
}

#[derive(Debug, Serialize)]
pub struct Goal {
    pub id: i64,
    pub objective: String,
    pub state: State,
}

fn read_goal(row: &rusqlite::Row<'_>) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get(0)?,
        objective: row.get(1)?,
        state: State::from_db(row.get(2)?)?,
    })
}

#[derive(Debug, Serialize)]
pub struct Event {
    pub seq: i64,
    pub created: String,
    pub state: String,
    pub detail: String,
}

pub struct Store {
    db: Connection,
    project: String,
}

impl Store {
    pub fn open(path: &Path, root: &Path) -> Result<Self> {
        let root = root
            .canonicalize()
            .context("No se encuentra la carpeta del proyecto")?;
        ensure!(root.is_dir(), "La raíz debe ser un directorio");
        let project = root
            .to_str()
            .context("Ruta de proyecto no válida como UTF-8")?
            .to_owned();
        Self::open_inner(path, Some(project))
    }

    /// Inspect or export all projects without registering the working directory.
    pub fn open_catalog(path: &Path) -> Result<Self> {
        Self::open_inner(path, None)
    }

    fn open_inner(path: &Path, project: Option<String>) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        // SQLite table rebuilds require foreign keys off outside the transaction.
        db.pragma_update(None, "foreign_keys", false)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version = tx.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?;
        ensure!(
            (0..=7).contains(&version),
            "Versión de esquema no compatible: {version}"
        );
        if (1..7).contains(&version) && path != Path::new(":memory:") {
            portable::safety_copy(path, version)?;
        }
        if version == 0 {
            tx.execute_batch(include_str!("../migrations/001.sql"))?;
        }
        if version < 2 {
            tx.execute_batch(include_str!("../migrations/002.sql"))?;
            ensure!(
                !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
                "Referencias rotas al migrar objetivos"
            );
        }
        if version < 3 {
            tx.execute_batch(include_str!("../migrations/003.sql"))?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("../migrations/004.sql"))?;
            ensure!(
                !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
                "Referencias rotas al migrar ciclos"
            );
        }
        if version < 5 {
            tx.execute_batch(include_str!("../migrations/005.sql"))?;
            ensure!(
                !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
                "Referencias rotas al migrar la memoria"
            );
        }
        if version < 6 {
            graph::index_failures(&tx, None)?;
            tx.pragma_update(None, "user_version", 6)?;
        }
        if version < 7 {
            portable::migrate(&tx)?;
        }
        let project = if let Some(project) = project {
            tx.execute(
                "INSERT INTO projects(id,root) VALUES(?,?) ON CONFLICT(root) DO NOTHING",
                params![uuid::Uuid::new_v4().to_string(), project],
            )?;
            let project: String =
                tx.query_row("SELECT id FROM projects WHERE root=?", [&project], |r| {
                    r.get(0)
                })?;
            project
        } else {
            String::new()
        };
        tx.commit()?;
        db.pragma_update(None, "foreign_keys", true)?;
        Ok(Self { db, project })
    }

    pub fn list(&self) -> Result<Vec<Goal>> {
        let mut query = self
            .db
            .prepare("SELECT id, objective, state FROM goals WHERE project=? ORDER BY id DESC")?;
        Ok(query
            .query_map([&self.project], read_goal)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn add(&mut self, objective: &str, key: Option<&str>) -> Result<Goal> {
        self.create(objective, key, "manual", State::Queued)
            .map(|(g, _)| g)
    }

    fn create(
        &mut self,
        objective: &str,
        key: Option<&str>,
        kind: &str,
        state: State,
    ) -> Result<(Goal, bool)> {
        let objective = objective.trim();
        ensure!(!objective.is_empty(), "El objetivo está vacío");
        let key = key.map(str::trim);
        ensure!(key != Some(""), "Clave vacía");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(k) = key {
            let existing=tx.query_row("SELECT id, objective, state FROM goals WHERE project=? AND kind=? AND request_key=?",params![self.project,kind,k],read_goal).optional()?;
            if let Some(g) = existing {
                ensure!(g.objective == objective, "Clave ya usada con otro objetivo");
                return Ok((g, false));
            }
        }
        tx.execute(
            "INSERT INTO goals(project,kind,request_key,objective,state) VALUES(?,?,?,?,?)",
            params![self.project, kind, key, objective, state.name()],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO events(goal,state,detail) VALUES(?,?,?)",
            params![id, state.name(), "Alta"],
        )?;
        tx.commit()?;
        Ok((
            Goal {
                id,
                objective: objective.into(),
                state,
            },
            true,
        ))
    }

    pub fn change(&mut self, id: i64, action: Transition) -> Result<Goal> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut goal = tx
            .query_row(
                "SELECT id,objective,state FROM goals WHERE project=? AND id=?",
                params![self.project, id],
                read_goal,
            )
            .optional()?
            .context("Objetivo ajeno o inexistente")?;
        goal.state = match (goal.state, action) {
            (State::Queued, Transition::Pause) => State::Paused,
            (State::Paused, Transition::Resume) => State::Queued,
            (State::Queued | State::Paused, Transition::Cancel) => State::Cancelled,
            _ => bail!("Transición no permitida desde {}", goal.state.name()),
        };
        tx.execute(
            "UPDATE goals SET state=? WHERE id=?",
            params![goal.state.name(), id],
        )?;
        tx.execute(
            "INSERT INTO events(goal,state,detail) VALUES(?,?,?)",
            params![id, goal.state.name(), "Usuario"],
        )?;
        tx.commit()?;
        Ok(goal)
    }

    pub fn history(&self, id: i64) -> Result<Vec<Event>> {
        let mut stmt=self.db.prepare("SELECT seq,created,e.state,detail FROM events e JOIN goals g ON e.goal=g.id WHERE g.project=? AND g.id=? ORDER BY seq")?;
        let events = stmt
            .query_map(params![self.project, id], |r| {
                Ok(Event {
                    seq: r.get(0)?,
                    created: r.get(1)?,
                    state: r.get(2)?,
                    detail: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ensure!(!events.is_empty(), "Objetivo ajeno o inexistente");
        Ok(events)
    }

    /// The claim is committed before running the worker. A crash leaves a visible
    /// running record. Retrying with the same key never repeats external effects.
    pub fn run_pilot<F>(
        &mut self,
        objective: &str,
        key: Option<&str>,
        work: F,
    ) -> Result<(Goal, bool)>
    where
        F: FnOnce() -> Result<(String, Vec<Edge>)>,
    {
        self.execute(objective, key, "pilot", |_| work())
    }

    pub fn run_delegation<F>(&mut self, objective: &str, key: &str, work: F) -> Result<(Goal, bool)>
    where
        F: FnOnce(&dyn Fn(&str) -> Result<()>) -> Result<(String, Vec<Edge>)>,
    {
        self.execute(objective, Some(key), "delegation", work)
    }

    fn execute<F>(
        &mut self,
        objective: &str,
        key: Option<&str>,
        kind: &str,
        work: F,
    ) -> Result<(Goal, bool)>
    where
        F: FnOnce(&dyn Fn(&str) -> Result<()>) -> Result<(String, Vec<Edge>)>,
    {
        let (mut g, claimed) = self.create(objective, key, kind, State::Running)?;
        if !claimed {
            return Ok((g, false));
        }
        let result = work(&|detail| {
            self.db.execute(
                "INSERT INTO events(goal,state,detail) VALUES(?, 'running', ?)",
                params![g.id, detail],
            )?;
            Ok(())
        });
        let (state, detail, edges) = match &result {
            Ok((detail, edges)) => (State::Review, detail.clone(), edges.as_slice()),
            Err(e) => (State::Failed, format!("{e:#}"), &[][..]),
        };
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for e in edges {
            tx.execute(
                "INSERT OR IGNORE INTO evidence(goal,source,relation,target) VALUES(?,?,?,?)",
                params![g.id, e.source, e.relation, e.target],
            )?;
        }
        tx.execute(
            "UPDATE goals SET state=? WHERE id=?",
            params![state.name(), g.id],
        )?;
        tx.execute(
            "INSERT INTO events(goal,state,detail) VALUES(?,?,?)",
            params![g.id, state.name(), detail],
        )?;
        if kind == "cycle" && state == State::Failed {
            graph::index_failures(&tx, Some(g.id))?;
        }
        tx.commit()?;
        g.state = state;
        result.with_context(|| format!("Falló la ejecución #{}", g.id))?;
        Ok((g, true))
    }

    pub fn memory(&self, id: i64, origin: &str, depth: u8) -> Result<Vec<Edge>> {
        ensure!((1..=8).contains(&depth), "Usa una profundidad de 1 a 8");
        let mut stmt = self.db.prepare(
            "WITH RECURSIVE reach(node,level) AS (
                SELECT ?1,0 FROM goals WHERE project=?2 AND id=?3
                UNION
                SELECT e.target,r.level+1 FROM reach r JOIN evidence e
                  ON e.goal=?3 AND e.source=r.node WHERE r.level < ?4
             )
             SELECT DISTINCT source,relation,target FROM evidence e JOIN reach r
             ON e.goal=?3 AND e.source=r.node WHERE r.level < ?4 ORDER BY 1,2,3",
        )?;
        Ok(stmt
            .query_map(params![origin, self.project, id, depth], |r| {
                Ok(Edge {
                    source: r.get(0)?,
                    relation: r.get(1)?,
                    target: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

impl Store {
    pub fn mode(&self) -> Result<Option<crate::Mode>> {
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT mode_json FROM project_settings WHERE project=?",
                [&self.project],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|s| serde_json::from_str(&s).context("Configuración de equipo inválida"))
            .transpose()
    }
    pub fn set_mode(&self, mode: &crate::Mode) -> Result<()> {
        mode.validate()?;
        self.db.execute("INSERT INTO project_settings(project,mode_json) VALUES(?,?) ON CONFLICT(project) DO UPDATE SET mode_json=excluded.mode_json",params![self.project,serde_json::to_string(mode)?])?;
        Ok(())
    }
}

const EFFORT_SELECT_SQL: &str = "SELECT policy_json FROM effort_settings WHERE project=?";
const EFFORT_UPSERT_SQL: &str = "INSERT INTO effort_settings(project,policy_json) VALUES(?,?) ON CONFLICT(project) DO UPDATE SET policy_json=excluded.policy_json";

fn decode_effort_policy(raw: Option<String>) -> Result<crate::effort::Policy> {
    Ok(raw
        .map(|s| serde_json::from_str(&s).context("Configuración de esfuerzo inválida"))
        .transpose()?
        .unwrap_or_default())
}

impl Store {
    pub fn effort_policy(&self) -> Result<crate::effort::Policy> {
        let raw: Option<String> = self
            .db
            .query_row(EFFORT_SELECT_SQL, [&self.project], |r| r.get(0))
            .optional()?;
        decode_effort_policy(raw)
    }
    pub fn set_effort_policy(&self, policy: &crate::effort::Policy) -> Result<()> {
        self.db.execute(
            EFFORT_UPSERT_SQL,
            params![self.project, serde_json::to_string(policy)?],
        )?;
        Ok(())
    }
    /// Lectura, edición y escritura atómicas de la política. Devuelve la política confirmada.
    pub fn update_effort_policy(
        &mut self,
        edit: impl FnOnce(&mut crate::effort::Policy) -> Result<()>,
    ) -> Result<crate::effort::Policy> {
        let project = &self.project;
        crate::atomic::update_json(
            &mut self.db,
            project,
            EFFORT_SELECT_SQL,
            EFFORT_UPSERT_SQL,
            |raw| {
                let mut policy = decode_effort_policy(raw)?;
                edit(&mut policy)?;
                Ok((serde_json::to_string(&policy)?, policy))
            },
        )
    }
}

impl Store {
    pub fn run_cycle<F>(&mut self, objective: &str, key: &str, work: F) -> Result<(Goal, bool)>
    where
        F: FnOnce(&dyn Fn(&str) -> Result<()>) -> Result<(String, Vec<Edge>)>,
    {
        self.execute(objective, Some(key), "cycle", work)
    }

    pub fn cycle_review(&self, id: i64) -> Result<(State, String)> {
        Self::review_row(&self.db, &self.project, id)
    }

    fn review_row(db: &Connection, project: &str, id: i64) -> Result<(State, String)> {
        db.query_row(
            "SELECT g.state,e.detail FROM goals g JOIN events e ON g.id=e.goal
          WHERE g.id=? AND g.project=? AND g.kind='cycle' AND e.state='review'",
            params![id, project],
            |row| Ok((State::from_db(row.get(0)?)?, row.get(1)?)),
        )
        .optional()?
        .context("No hay una propuesta revisada para este ciclo y proyecto")
    }

    /// Serialize concurrent decisions and check the exact receipt again under lock.
    pub fn decide_cycle(
        &mut self,
        id: i64,
        approve: bool,
        action: impl FnOnce(&str) -> Result<()>,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (state, detail) = Self::review_row(&tx, &self.project, id)?;
        ensure!(state == State::Review, "Este ciclo ya se resolvió");
        let next = if approve {
            action(&detail)?;
            State::Applied
        } else {
            State::Rejected
        };
        tx.execute(
            "UPDATE goals SET state=? WHERE id=?",
            params![next.name(), id],
        )?;
        tx.execute(
            "INSERT INTO events(goal,state,detail) VALUES(?,?,?)",
            params![id, next.name(), "Decisión del usuario"],
        )?;
        tx.commit()?;
        Ok(())
    }
}
