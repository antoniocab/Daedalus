pub mod chat;
mod cycles;
mod graph;
mod identity;
pub use identity::{LinkStatus, ProjectDecision, ProjectIdentityConflict, ProjectLink};
mod instances;
mod schedule;
mod usage;
pub use cycles::CycleError;
pub use instances::Binding;
pub use schedule::{CycleCharge, Wait};
mod portable;
mod relay;
mod transitions;
mod workspace;
use crate::Edge;
use anyhow::{Context, Result, bail, ensure};
pub use graph::{Fact, MemoryInput};
pub use portable::ProjectData;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use std::{path::Path, time::Duration};
use uuid::Uuid;
pub use workspace::{GoalError, GoalStatus};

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
            (0..=12).contains(&version),
            "Versión de esquema no compatible: {version}"
        );
        if (1..12).contains(&version) && path != Path::new(":memory:") {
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
        if version < 8 {
            tx.execute_batch(include_str!("../migrations/008.sql"))?;
        }
        if version < 9 {
            // v8 could have any subset of the local tables. Preserve legacy IDs
            // (including quota pool keys) before validating all references.
            let legacy=tx.prepare("SELECT 1 FROM pragma_table_info('runtime_instances') WHERE name='adapter'
                UNION ALL SELECT 1 FROM pragma_table_info('runtime_profiles') WHERE name='adapter'
                AND NOT EXISTS(SELECT 1 FROM pragma_table_info('runtime_profiles') WHERE name='account_key')")?.exists([])?;
            if legacy {
                tx.execute_batch(include_str!("../migrations/009_legacy.sql"))?;
            }
            tx.execute_batch(include_str!("../migrations/009.sql"))?;
            if legacy {
                tx.execute_batch("INSERT INTO runtime_profiles(id,adapter,is_default) SELECT id,adapter,1 FROM profiles_v8;
                    INSERT INTO runtime_instances(id,project,alias,profile,spec,thread)
                    SELECT id,project,alias,profile,spec,thread FROM instances_v8;
                    UPDATE usage_cache SET failed=1 WHERE profile IN
                        (SELECT id FROM runtime_profiles WHERE adapter='codex');
                    DROP TABLE temp.instances_v8;
                    DROP TABLE temp.profiles_v8;")?;
            }
            tx.execute_batch(include_str!("../migrations/009_ledger.sql"))?;
            ensure!(
                !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
                "Referencias rotas al migrar perfiles"
            );
            tx.pragma_update(None, "user_version", 9)?;
        }
        if version < 10 {
            tx.execute_batch(include_str!("../migrations/010.sql"))?;
            ensure!(
                !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
                "Referencias rotas al migrar proyectos"
            );
        }
        if version < 11 {
            tx.execute_batch(include_str!("../migrations/011.sql"))?;
            let mut rows = tx.prepare(
                "SELECT id,project FROM goals WHERE id NOT IN (SELECT goal FROM goal_links)",
            )?;
            let mut insert =
                tx.prepare("INSERT INTO goal_links(goal,project,uuid) VALUES(?,?,?)")?;
            let mut cursor = rows.query([])?;
            while let Some(row) = cursor.next()? {
                insert.execute(params![
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    Uuid::new_v4().to_string()
                ])?;
            }
            ensure!(
                !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
                "Referencias rotas al migrar objetivos"
            );
        }
        if version < 12 {
            if !tx
                .prepare("SELECT 1 FROM pragma_table_info('facts') WHERE name='independent'")?
                .exists([])?
            {
                tx.execute_batch(
                    "ALTER TABLE facts ADD COLUMN independent INTEGER NOT NULL DEFAULT 1;
                ALTER TABLE facts ADD COLUMN pending INTEGER NOT NULL DEFAULT 0;
                ALTER TABLE facts ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
                ALTER TABLE facts ADD COLUMN excluded INTEGER NOT NULL DEFAULT 0;",
                )?;
            }
            tx.execute_batch(include_str!("../migrations/012.sql"))?;
        }
        // Keep the migration even when the checkout still needs confirmation.
        tx.commit()?;
        db.pragma_update(None, "foreign_keys", true)?;
        let mut store = Self {
            db,
            project: String::new(),
        };
        if let Some(path) = project {
            let id = store.register_project(Path::new(&path))?;
            store.project = id.to_string();
        }
        Ok(store)
    }

    pub fn list(&self) -> Result<Vec<Goal>> {
        self.cycle_root()?;
        let mut query = self.db.prepare(
            "SELECT id, objective, state, kind FROM goals WHERE project=? ORDER BY id DESC",
        )?;
        Ok(query
            .query_map([&self.project], workspace::public_goal)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn add(&mut self, objective: &str, key: Option<&str>) -> Result<Goal> {
        self.create(objective, key, "manual", State::Queued, None)
            .map(|(g, _)| g)
    }

    fn create(
        &mut self,
        objective: &str,
        key: Option<&str>,
        kind: &str,
        state: State,
        thread: Option<Uuid>,
    ) -> Result<(Goal, bool)> {
        self.cycle_root()?;
        let objective = objective.trim();
        ensure!(!objective.is_empty(), "El objetivo está vacío");
        let key = key.map(str::trim);
        ensure!(key != Some(""), "Clave vacía");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let thread = thread.map(|v| v.to_string());
        if let Some(ref t) = thread {
            ensure!(
                tx.prepare("SELECT 1 FROM chat_sessions WHERE project=? AND id=?")?
                    .exists(params![self.project, t])?,
                GoalError::UnknownThread
            );
        }
        if let Some(k) = key {
            let existing=tx.query_row("SELECT id, objective, state FROM goals WHERE project=? AND kind=? AND request_key=?",params![self.project,kind,k],read_goal).optional()?;
            if let Some(g) = existing {
                let linked: Option<String> =
                    tx.query_row("SELECT thread FROM goal_links WHERE goal=?", [g.id], |r| {
                        r.get(0)
                    })?;
                ensure!(
                    g.objective == objective && linked == thread,
                    GoalError::Conflict
                );
                return Ok((g, false));
            }
        }
        if let Some(t) = &thread {
            let archived: bool = tx.query_row(
                "SELECT COALESCE((SELECT json_extract(body,'$.kind') FROM chat_events
                 WHERE project=? AND session=? ORDER BY seq DESC LIMIT 1),'')='archive'",
                params![self.project, t],
                |r| r.get(0),
            )?;
            ensure!(!archived, GoalError::InvalidTransition);
        }
        let inserted = tx.execute(
            "INSERT INTO goals(project,kind,request_key,objective,state) VALUES(?,?,?,?,?)",
            params![self.project, kind, key, objective, state.name()],
        )?;
        ensure!(inserted == 1, "No se creó el objetivo");
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO goal_links(project,goal,uuid,thread) VALUES(?,?,?,?)",
            params![self.project, id, Uuid::new_v4().to_string(), thread],
        )?;
        transitions::record(&tx, &self.project, id, state, "Alta")?;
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
        self.cycle_root()?;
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
            .ok_or(GoalError::Missing)?;
        ensure!(
            !tx.prepare("SELECT 1 FROM goals WHERE id=? AND kind='cycle'")?
                .exists([id])?,
            GoalError::InvalidTransition
        );
        let previous = goal.state;
        goal.state = match (previous, action) {
            (State::Queued, Transition::Pause) => State::Paused,
            (State::Paused, Transition::Resume) => State::Queued,
            (State::Queued | State::Paused, Transition::Cancel) => State::Cancelled,
            _ => bail!(GoalError::InvalidTransition),
        };
        transitions::transition(&tx, &self.project, id, previous, goal.state, "Usuario")?;
        tx.commit()?;
        Ok(goal)
    }

    pub fn history(&self, id: i64) -> Result<Vec<Event>> {
        self.cycle_root()?;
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
        let (mut g, claimed) = self.create(objective, key, kind, State::Running, None)?;
        if !claimed {
            return Ok((g, false));
        }
        let result = work(&|detail| {
            // Progress is independent of the worker's final transaction.
            let tx = self.db.unchecked_transaction()?;
            transitions::record(&tx, &self.project, g.id, State::Running, detail)?;
            tx.commit()?;
            Ok(())
        });
        let (state, detail, edges) = match &result {
            Ok((detail, edges)) => (State::Review, detail.clone(), edges.as_slice()),
            Err(e) => (State::Failed, format!("{e:#}"), &[][..]),
        };
        self.finish(g.id, kind, state, &detail, edges)?;
        g.state = state;
        result.with_context(|| format!("Falló la ejecución #{}", g.id))?;
        Ok((g, true))
    }

    fn finish(
        &mut self,
        id: i64,
        kind: &str,
        state: State,
        detail: &str,
        edges: &[Edge],
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::finish_in(&tx, &self.project, id, kind, state, detail, edges)?;
        tx.commit()?;
        Ok(())
    }

    fn finish_in(
        tx: &rusqlite::Transaction<'_>,
        project: &str,
        id: i64,
        kind: &str,
        state: State,
        detail: &str,
        edges: &[Edge],
    ) -> Result<()> {
        for e in edges {
            tx.execute(
                "INSERT OR IGNORE INTO evidence(goal,source,relation,target) VALUES(?,?,?,?)",
                params![id, e.source, e.relation, e.target],
            )?;
        }
        transitions::transition(tx, project, id, State::Running, state, detail)?;
        if kind == "cycle" && state == State::Review {
            tx.execute("DELETE FROM cycle_checkpoints WHERE goal=?", [id])?;
        }
        if kind == "cycle" && state == State::Failed {
            graph::index_failures(tx, Some(id))?;
        }
        Ok(())
    }

    pub fn memory(&self, id: i64, origin: &str, depth: u8) -> Result<Vec<Edge>> {
        self.read_edges(id, origin, depth, None)
            .map(|(edges, _)| edges)
    }

    /// Keep a single graph response within the IPC frame, even for escaped text.
    pub fn bounded_memory(&self, id: i64, origin: &str, depth: u8) -> Result<(Vec<Edge>, bool)> {
        self.cycle_root()?;
        ensure!(
            !origin.trim().is_empty(),
            MemoryInput("Falta el nodo de origen")
        );
        ensure!(
            self.db
                .prepare_cached("SELECT 1 FROM goals WHERE project=? AND id=?")?
                .exists(params![self.project, id])?,
            GoalError::Missing
        );
        self.read_edges(id, origin, depth, Some(14000))
    }

    fn read_edges(
        &self,
        id: i64,
        origin: &str,
        depth: u8,
        budget: Option<usize>,
    ) -> Result<(Vec<Edge>, bool)> {
        ensure!(
            (1..=8).contains(&depth),
            MemoryInput("Usa una profundidad de 1 a 8")
        );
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
        let rows = stmt.query_map(params![origin, self.project, id, depth], |r| {
            Ok(Edge {
                source: r.get(0)?,
                relation: r.get(1)?,
                target: r.get(2)?,
            })
        })?;
        let mut edges = Vec::new();
        let mut used = 2;
        for row in rows {
            let edge = row?;
            if let Some(max) = budget {
                used += serde_json::to_vec(&edge)?.len() + usize::from(!edges.is_empty());
                if used > max {
                    return Ok((edges, true));
                }
            }
            edges.push(edge);
        }
        Ok((edges, false))
    }
}

impl Store {
    pub fn mode(&self) -> Result<Option<crate::Mode>> {
        self.cycle_root()?;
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
        self.cycle_root()?;
        mode.validate()?;
        let json = match mode {
            crate::Mode::Team { team } => serde_json::to_string(&crate::Mode::Team {
                team: team.clone().normalized(),
            })?,
            _ => serde_json::to_string(mode)?,
        };
        self.db.execute("INSERT INTO project_settings(project,mode_json) VALUES(?,?) ON CONFLICT(project) DO UPDATE SET mode_json=excluded.mode_json",params![self.project,json])?;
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
        self.cycle_root()?;
        let raw: Option<String> = self
            .db
            .query_row(EFFORT_SELECT_SQL, [&self.project], |r| r.get(0))
            .optional()?;
        decode_effort_policy(raw)
    }
    pub fn set_effort_policy(&self, policy: &crate::effort::Policy) -> Result<()> {
        self.cycle_root()?;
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
        self.cycle_root()?;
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
        self.cycle_root()?;
        Self::review_row(&self.db, &self.project, id)
    }

    fn review_row(db: &Connection, project: &str, id: i64) -> Result<(State, String)> {
        db.query_row(
            "SELECT g.state,e.detail FROM goals g JOIN events e ON g.id=e.goal
          WHERE g.id=? AND g.project=? AND g.kind='cycle' AND e.state='review' ORDER BY e.seq LIMIT 1",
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
        self.cycle_root()?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (state, detail) = Self::review_row(&tx, &self.project, id)?;
        ensure!(state == State::Review, "Este ciclo ya se resolvió");
        ensure!(
            !tx.prepare("SELECT 1 FROM cycle_intents WHERE goal=? AND expected IS NOT NULL")?
                .exists([id])?,
            CycleError::Uncertain
        );
        tx.execute("DELETE FROM cycle_intents WHERE goal=?", [id])?;
        let next = if approve {
            State::Applied
        } else {
            State::Rejected
        };
        transitions::transition(
            &tx,
            &self.project,
            id,
            State::Review,
            next,
            "Decisión del usuario",
        )?;
        // Stage both writes before touching files. An action error rolls them back.
        if approve {
            action(&detail)?;
        }
        tx.commit()?;
        Ok(())
    }
}
