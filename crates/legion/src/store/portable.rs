//! Offline logical exports. Local paths are kept outside the portable record.
use super::{Connection, Store, TransactionBehavior, params};
use anyhow::{Context, Result, ensure};
use rusqlite::backup::{Backup, StepResult};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use uuid::Uuid;

fn snapshot(db: &Connection, dest: &mut Connection) -> Result<()> {
    ensure!(
        matches!(Backup::new(db, dest)?.step(-1)?, StepResult::Done),
        "SQLite ocupada. Se canceló la copia."
    );
    ensure!(
        dest.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok",
        "Copia SQLite inconsistente"
    );
    Ok(())
}

pub(super) fn safety_copy(path: &Path, version: i64) -> Result<()> {
    // A second read connection sees the committed schema before migration.
    let parent = path.parent().context("Ruta de base inválida")?;
    let file = tempfile::NamedTempFile::new_in(parent)?;
    let source = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut dst = Connection::open(file.path())?;
    snapshot(&source, &mut dst)?;
    drop(dst);
    let name = path
        .file_name()
        .context("Falta nombre de base")?
        .to_string_lossy();
    let dest = parent.join(format!("{name}.pre-v{version}-{}.sqlite3", Uuid::new_v4()));
    file.as_file().sync_all()?;
    file.persist_noclobber(&dest)?;
    eprintln!(
        "Copia local de seguridad previa a la migración · {}",
        dest.display()
    );
    Ok(())
}

pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(include_str!("../../migrations/007.sql"))?;
    let mut query=db.prepare("SELECT project FROM goals UNION SELECT project FROM facts UNION SELECT project FROM project_settings UNION SELECT project FROM effort_settings")?;
    let paths = query
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for root in paths {
        let id = Uuid::new_v4().to_string();
        db.execute(
            "INSERT INTO projects(id,root) VALUES(?,?)",
            params![id, root],
        )?;
        for table in ["goals", "facts", "project_settings", "effort_settings"] {
            db.execute(
                &format!("UPDATE {table} SET project=? WHERE project=?"),
                params![id, root],
            )?;
        }
    }
    ensure!(
        !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "Referencias rotas al migrar UUID"
    );
    Ok(())
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectData {
    pub id: Uuid,
    pub name: String,
    pub goals: Vec<Task>,
    pub facts: Vec<Relation>,
    #[serde(default)]
    pub sessions: Vec<super::chat::Session>,
    mode: Option<crate::Mode>,
    effort: Option<crate::effort::Policy>,
}
#[derive(Serialize, Deserialize)]
pub struct Task {
    #[serde(default)]
    uuid: Option<Uuid>,
    #[serde(default)]
    thread: Option<Uuid>,
    id: i64,
    kind: String,
    key: Option<String>,
    objective: String,
    state: String,
    events: Vec<(String, String, String)>,
    evidence: Vec<(String, String, String)>,
}
fn independent_default() -> bool {
    true
}
#[derive(Serialize, Deserialize)]
pub struct Relation {
    #[serde(default = "independent_default")]
    independent: bool,
    #[serde(default)]
    pending: bool,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    excluded: bool,
    #[serde(default)]
    threads: Vec<Uuid>,
    goal: Option<i64>,
    source: String,
    relation: String,
    target: String,
    created: String,
}

impl Store {
    pub fn approval_salt(&self) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT approval_salt FROM projects WHERE id=?",
            [&self.project],
            |r| r.get(0),
        )?)
    }
    pub fn imported(&self, digest: &str) -> Result<bool> {
        Ok(self
            .db
            .prepare("SELECT 1 FROM projects WHERE id=? AND imported=?")?
            .exists(params![self.project, digest])?)
    }
    pub fn project_id(&self) -> &str {
        &self.project
    }
    pub fn projects(&self) -> Result<Vec<(String, PathBuf)>> {
        let mut stmt = self
            .db
            .prepare("SELECT id,root FROM projects WHERE root IS NOT NULL ORDER BY root")?;
        Ok(stmt
            .query_map([], |r| {
                Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?)))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn export(&self, all: bool) -> Result<Vec<(PathBuf, ProjectData)>> {
        if !all {
            self.cycle_root()?;
        }
        let mut copy = Connection::open_in_memory()?;
        snapshot(&self.db, &mut copy)?;
        let mut view = Store {
            db: copy,
            project: self.project.clone(),
        };
        if all {
            ensure!(
                !view
                    .db
                    .prepare("SELECT 1 FROM projects WHERE root IS NULL")?
                    .exists([])?,
                "Hay proyectos desvinculados. Usa backup links y localízalos antes de exportar todo."
            );
        }
        let mut result = Vec::new();
        for (project, path) in view.projects()? {
            if !all && project != self.project {
                continue;
            }
            view.project = project.clone();
            view.cycle_root()?;
            let mut query = view.db.prepare(
                "SELECT g.id,g.kind,g.request_key,g.objective,g.state,l.uuid,l.thread
                 FROM goals g LEFT JOIN goal_links l ON l.goal=g.id WHERE g.project=? ORDER BY g.id",
            )?;
            let mut goals = query
                .query_map([&project], |r| {
                    Ok(Task {
                        id: r.get(0)?,
                        kind: r.get(1)?,
                        key: r.get(2)?,
                        objective: r.get(3)?,
                        state: r.get(4)?,
                        uuid: Some(super::workspace::uuid(r, 5)?),
                        thread: super::workspace::thread(r, 6)?,
                        events: vec![],
                        evidence: vec![],
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut ev = view
                .db
                .prepare("SELECT state,detail,created FROM events WHERE goal=? ORDER BY seq")?;
            let mut edges=view.db.prepare("SELECT source,relation,target FROM evidence WHERE goal=? ORDER BY source,relation,target")?;
            for g in &mut goals {
                g.events = ev
                    .query_map([g.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                g.evidence = edges
                    .query_map([g.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<rusqlite::Result<_>>()?;
            }
            let mut stmt = view.db.prepare(
                "SELECT goal,source,relation,target,created,independent,pending,pinned,excluded,id FROM facts WHERE project=? ORDER BY id",
            )?;
            let facts = stmt
                .query_map([&project], |r| {
                    let threads=view.db.prepare("SELECT thread FROM fact_threads WHERE project=? AND fact=? ORDER BY thread")?.query_map(params![project,r.get::<_,i64>(9)?],|row|super::workspace::uuid(row,0))?.collect::<rusqlite::Result<_>>()?;
                    Ok(Relation {
                        threads, independent:r.get(5)?,pending:r.get(6)?,pinned:r.get(7)?,excluded:r.get(8)?,
                        goal: r.get(0)?,
                        source: r.get(1)?,
                        relation: r.get(2)?,
                        target: r.get(3)?,
                        created: r.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            let data = ProjectData {
                id: project.parse()?,
                name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                goals,
                facts,
                sessions: view
                    .threads()?
                    .into_iter()
                    .map(|(id, _)| view.session(id))
                    .collect::<Result<_>>()?,
                mode: view.mode()?,
                effort: if view
                    .db
                    .prepare(super::EFFORT_SELECT_SQL)?
                    .exists([&project])?
                {
                    Some(view.effort_policy()?)
                } else {
                    None
                },
            };
            result.push((path, data));
        }
        ensure!(!result.is_empty(), "No quedan proyectos para exportar");
        Ok(result)
    }

    /// The caller publishes only prevalidated files. On replay the callback is skipped.
    pub fn import(
        &mut self,
        data: &ProjectData,
        digest: &str,
        fork: bool,
        publish: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        self.import_into(None, data, digest, fork, publish)
    }

    /// Register a new restore target only inside the import transaction.
    pub fn import_into(
        &mut self,
        root: Option<&Path>,
        data: &ProjectData,
        digest: &str,
        fork: bool,
        publish: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        self.import_staged(root, None, data, digest, fork, publish)
    }

    /// The published directory must be the exact checkout prepared here.
    pub fn import_staged(
        &mut self,
        root: Option<&Path>,
        stage: Option<&Path>,
        data: &ProjectData,
        digest: &str,
        fork: bool,
        publish: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let target = if let Some(root) = root {
            let path = root.canonicalize()?;
            ensure!(path.is_dir(), "Destino inválido");
            super::identity::register(&tx, path.to_str().context("Ruta inválida")?)?
        } else {
            self.project.clone()
        };
        let (destination, original) = super::identity::verified_checkout(&tx, &target)?;
        let previous: Option<String> =
            tx.query_row("SELECT imported FROM projects WHERE id=?", [&target], |r| {
                r.get(0)
            })?;
        if previous.as_deref() == Some(digest) {
            return Ok(false);
        }
        vacant(&tx, &target)?;
        let id = if fork { Uuid::new_v4() } else { data.id }.to_string();
        ensure!(
            !tx.prepare("SELECT 1 FROM projects WHERE id=?")?
                .exists([&id])?,
            "El UUID ya existe. Usa move o --fork, sin sobreescribir el proyecto."
        );
        tx.execute(
            "UPDATE projects SET id=?,imported=?,approval_salt=? WHERE id=?",
            params![id, digest, Uuid::new_v4().to_string(), target],
        )?;
        for session in &data.sessions {
            super::chat::restore(&tx, &id, session)?;
        }
        if let Some(mode) = &data.mode {
            mode.validate()?;
            tx.execute(
                "INSERT INTO project_settings VALUES(?,?)",
                params![id, serde_json::to_string(mode)?],
            )?;
        }
        if let Some(policy) = &data.effort {
            tx.execute(
                "INSERT INTO effort_settings VALUES(?,?)",
                params![id, serde_json::to_string(policy)?],
            )?;
        }
        let mut ids = BTreeMap::new();
        for g in &data.goals {
            // Portable history deliberately excludes checkpoints and quota schedules.
            let interrupted_cycle =
                g.kind == "cycle" && matches!(g.state.as_str(), "queued" | "paused" | "running");
            let state = match g.state.as_str() {
                _ if interrupted_cycle => "failed",
                "running" => "failed",
                "queued" => "paused",
                s => s,
            };
            tx.execute(
                "INSERT INTO goals(project,kind,request_key,objective,state) VALUES(?,?,?,?,?)",
                params![id, g.kind, g.key, g.objective, state],
            )?;
            let new = tx.last_insert_rowid();
            let uuid = g.uuid.unwrap_or_else(Uuid::new_v4);
            ensure!(!uuid.is_nil(), "UUID de objetivo vacío");
            tx.execute(
                "INSERT INTO goal_links(project,goal,uuid,thread) VALUES(?,?,?,?)",
                params![id, new, uuid.to_string(), g.thread.map(|v| v.to_string())],
            )?;
            ensure!(ids.insert(g.id, new).is_none(), "Objetivo repetido");
            for (s, text, created) in &g.events {
                tx.execute(
                    "INSERT INTO events(goal,state,detail,created) VALUES(?,?,?,?)",
                    params![new, s, text, created],
                )?;
            }
            if state != g.state {
                let detail = if interrupted_cycle {
                    "Interrumpida al restaurar. Sin punto de continuación. Revisa el objetivo e inicia un ciclo con una clave nueva."
                } else {
                    "Interrumpida al restaurar. Sin reanudación automática."
                };
                tx.execute(
                    "INSERT INTO events(goal,state,detail) VALUES(?,?,?)",
                    params![new, state, detail],
                )?;
            }
            for (from, rel, to) in &g.evidence {
                tx.execute(
                    "INSERT INTO evidence VALUES(?,?,?,?)",
                    params![new, from, rel, to],
                )?;
            }
        }
        // Evidence insertion fires record_evidence. Rebuild exactly the active
        // projection so forgotten facts do not come back.
        tx.execute("DELETE FROM facts WHERE project=?", [&id])?;
        for f in &data.facts {
            let goal = f
                .goal
                .map(|old| ids.get(&old).context("Relación sin objetivo"))
                .transpose()?;
            ensure!(
                f.independent || (goal.is_none() && !f.threads.is_empty()),
                "Decisión sin origen"
            );
            tx.execute("INSERT INTO facts(project,goal,source,relation,target,created,independent,pending,pinned,excluded) VALUES(?,?,?,?,?,?,?,?,?,?)",params![id,goal,f.source,f.relation,f.target,f.created,f.independent,f.pending,f.pinned,f.excluded])?;
            let fact = tx.last_insert_rowid();
            for thread in &f.threads {
                tx.execute(
                    "INSERT INTO fact_threads VALUES(?,?,?)",
                    params![id, fact, thread.to_string()],
                )?;
            }
        }
        ensure!(
            !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
            "Referencias inválidas"
        );
        super::identity::verified_root(&tx, &id)?;
        let expected = match stage {
            Some(path) => super::identity::evidence(&path.canonicalize()?)?,
            None => original,
        };
        publish()?;
        ensure!(
            super::identity::evidence(&destination)? == expected,
            super::ProjectIdentityConflict
        );
        tx.execute(
            "UPDATE projects SET binding=? WHERE id=?",
            params![expected, id],
        )?;
        tx.commit()?;
        self.project = id;
        Ok(true)
    }
}
fn vacant(db: &Connection, id: &str) -> Result<()> {
    ensure!(!db.prepare("SELECT 1 FROM chat_sessions WHERE project=?1 UNION ALL SELECT 1 FROM goals WHERE project=?1 UNION ALL SELECT 1 FROM facts WHERE project=?1 UNION ALL SELECT 1 FROM project_settings WHERE project=?1 UNION ALL SELECT 1 FROM effort_settings WHERE project=?1 UNION ALL SELECT 1 FROM runtime_instances WHERE project=?1 UNION ALL SELECT 1 FROM delegation_policy WHERE project=?1 UNION ALL SELECT 1 FROM projects WHERE id=?1 AND imported IS NOT NULL")?.exists([id])?,"El proyecto de destino ya contiene datos");
    Ok(())
}
