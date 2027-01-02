//! Only a local, verified checkout may select a portable project UUID.
use super::{Connection, Store, TransactionBehavior, params};
use anyhow::{Context, Result, ensure};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::{
    fmt,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[derive(Debug)]
pub struct ProjectIdentityConflict;

impl fmt::Display for ProjectIdentityConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Identidad del proyecto sin verificar. Con el host cerrado usa backup links y después backup bind, move o separate con el UUID y --project.")
    }
}
impl std::error::Error for ProjectIdentityConflict {}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProjectDecision {
    Bind,
    Move,
    Separate,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    Verified,
    Unverified,
    Unavailable,
    Replaced,
    Detached,
}

#[derive(Serialize, Debug)]
pub struct ProjectLink {
    pub id: Uuid,
    pub root: PathBuf,
    pub status: LinkStatus,
}

// Never use mtime/ctime, Git HEAD or the origin URL. Normal edits, branches
// and multiple clones must not change or alias the checkout's identity.
pub(super) fn evidence(root: &Path) -> Result<String> {
    let meta = root.symlink_metadata()?;
    ensure!(
        meta.is_dir() && root.canonicalize()? == root,
        ProjectIdentityConflict
    );
    let born = meta
        .created()
        .ok()
        .and_then(|v| v.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|v| v.as_nanos());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(format!("unix:{}:{}:{born:?}", meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        Ok(format!(
            "created:{}",
            born.context("Sistema de archivos sin identidad de carpeta")?
        ))
    }
}

fn status(path: &Path, binding: Option<&str>) -> LinkStatus {
    match (binding, evidence(path)) {
        (_, Err(_)) => LinkStatus::Unavailable,
        (None, _) => LinkStatus::Unverified,
        (Some(expected), Ok(actual)) if expected == actual => LinkStatus::Verified,
        _ => LinkStatus::Replaced,
    }
}

pub(super) fn verified_root(db: &Connection, id: &str) -> Result<PathBuf> {
    Ok(verified_checkout(db, id)?.0)
}

pub(super) fn verified_checkout(db: &Connection, id: &str) -> Result<(PathBuf, String)> {
    ensure!(!id.is_empty(), "Selecciona un proyecto antes de operar");
    let (path, binding): (String, Option<String>) = db
        .prepare_cached("SELECT root,binding FROM projects WHERE id=? AND root IS NOT NULL")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or(ProjectIdentityConflict)?;
    let path = PathBuf::from(path);
    ensure!(
        status(&path, binding.as_deref()) == LinkStatus::Verified,
        ProjectIdentityConflict
    );
    Ok((path, binding.ok_or(ProjectIdentityConflict)?))
}

pub(super) fn register(db: &Connection, root: &str) -> Result<String> {
    let current = evidence(Path::new(root))?;
    let found: Option<(String, Option<String>)> = db
        .query_row(
            "SELECT id,binding FROM projects WHERE root=?",
            [root],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, stored)) = found {
        ensure!(stored.as_ref() == Some(&current), ProjectIdentityConflict);
        return Ok(id);
    }
    // A move needs confirmation, even when the new path is unclaimed.
    ensure!(
        !db.prepare("SELECT 1 FROM projects WHERE binding=?")?
            .exists([&current])?,
        ProjectIdentityConflict
    );
    let id = Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO projects(id,root,binding) VALUES(?,?,?)",
        params![id, root, current],
    )?;
    Ok(id)
}

impl Store {
    /// Check the live link without changing the catalog selection.
    pub fn project_root(&self, id: Uuid) -> Result<PathBuf> {
        verified_root(&self.db, &id.to_string())
    }

    pub fn project_links(&self) -> Result<Vec<ProjectLink>> {
        let mut stmt = self
            .db
            .prepare("SELECT id,root,detached_root,binding FROM projects ORDER BY id")?;
        let mut rows = stmt.query([])?;
        let mut links = Vec::new();
        while let Some(row) = rows.next()? {
            let id = row.get::<_, String>(0)?.parse()?;
            let (root, status) = match row.get::<_, Option<String>>(1)? {
                Some(root) => {
                    let root = PathBuf::from(root);
                    let status = status(&root, row.get::<_, Option<String>>(3)?.as_deref());
                    (root, status)
                }
                None => (
                    PathBuf::from(row.get::<_, String>(2)?),
                    LinkStatus::Detached,
                ),
            };
            links.push(ProjectLink { id, root, status });
        }
        Ok(links)
    }

    /// Cold administration under the exclusive profile lease. Never merge
    /// histories or infer consent from a matching path or Git remote.
    pub fn resolve_project(
        &mut self,
        uuid: Uuid,
        target: &Path,
        decision: ProjectDecision,
    ) -> Result<Uuid> {
        use ProjectDecision::*;
        self.project.clear();
        let path = target.canonicalize()?;
        let dest = path.to_str().context("Ruta de proyecto no válida")?;
        let id = uuid.to_string();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (old, binding): (Option<String>, Option<String>) = tx
            .query_row("SELECT root,binding FROM projects WHERE id=?", [&id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .context("UUID de proyecto desconocido")?;
        let current = evidence(&path)?;
        if let Some(old) = old.as_deref() {
            ensure!(
                status(Path::new(old), binding.as_deref()) != LinkStatus::Verified,
                "El proyecto original sigue vinculado"
            );
        }
        if decision == Move {
            ensure!(
                old.as_deref() != Some(dest),
                "Para confirmar la misma ruta usa bind"
            );
            ensure!(
                !tx.prepare("SELECT 1 FROM projects WHERE root=?")?
                    .exists([dest])?,
                "El destino ya está registrado"
            );
            if let Some(old) = old.as_deref()
                && Path::new(old).try_exists()?
            {
                ensure!(
                    binding.as_ref() == Some(&current),
                    "La ruta anterior existe y el destino no identifica al original"
                );
            }
        } else {
            ensure!(
                old.as_deref() == Some(dest),
                "El UUID no corresponde a esta ruta"
            );
        }
        ensure!(
            !tx.prepare("SELECT 1 FROM projects WHERE binding=? AND id<>?")?
                .exists(params![current, id])?,
            ProjectIdentityConflict
        );
        let selected = if decision == Separate {
            tx.execute(
                "UPDATE projects SET detached_root=root,root=NULL WHERE id=?",
                [&id],
            )?;
            register(&tx, dest)?
        } else {
            if binding.as_ref() != Some(&current) {
                revoke_checkout(&tx, &id)?;
            }
            tx.execute(
                "UPDATE projects SET root=?,detached_root=NULL,binding=? WHERE id=?",
                params![dest, current, id],
            )?;
            id
        };
        verified_root(&tx, &selected)?;
        let uuid = selected.parse()?;
        tx.commit()?;
        self.project = selected;
        Ok(uuid)
    }
}

// Do not replay old permissions or scheduled work on a different checkout.
// Keep in-flight receipts (expected IS NOT NULL) for manual reconciliation.
fn revoke_checkout(tx: &rusqlite::Transaction<'_>, id: &str) -> Result<()> {
    use super::{State, transitions};
    let mut revoked = tx.prepare(
        "DELETE FROM cycle_intents WHERE expected IS NULL
         AND goal IN (SELECT id FROM goals WHERE project=?) RETURNING goal",
    )?;
    let ids = revoked
        .query_map([id], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for goal in ids {
        transitions::record(
            tx,
            id,
            goal,
            State::Review,
            "Aprobación retirada al cambiar la carpeta",
        )?;
    }
    let mut held = tx.prepare(
        "UPDATE cycle_checkpoints SET phase='quota_hold' WHERE phase='quota'
        AND goal IN (SELECT id FROM goals WHERE project=? AND state='paused') RETURNING goal",
    )?;
    let ids = held
        .query_map([id], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for goal in ids {
        tx.execute("UPDATE quota_schedule SET wake=NULL WHERE goal=?", [goal])?;
        transitions::record(
            tx,
            id,
            goal,
            State::Paused,
            "Reanudación automática suspendida al cambiar la carpeta",
        )?;
    }
    // A claimed intent is evidence, never permission to execute again.
    // Carry only a verified receipt across the salt rotation. An invalid
    // receipt stays quarantined. No snapshot or user file is touched here.
    let salt = Uuid::new_v4().to_string();
    let mut pending = tx.prepare(
        "SELECT i.goal,i.token,p.approval_salt,
                (SELECT CAST(detail AS BLOB) FROM events
                 WHERE goal=g.id AND state='review' ORDER BY seq LIMIT 1)
         FROM cycle_intents i JOIN goals g ON g.id=i.goal JOIN projects p ON p.id=g.project
         WHERE g.project=? AND g.kind='cycle' AND g.state='review' AND i.expected IS NOT NULL",
    )?;
    let mut rows = pending.query([id])?;
    while let Some(row) = rows.next()? {
        let goal: i64 = row.get(0)?;
        let token: String = row.get(1)?;
        let previous: String = row.get(2)?;
        let raw: Option<Vec<u8>> = row.get(3)?;
        let Some(detail) = raw.as_deref().and_then(|v| std::str::from_utf8(v).ok()) else {
            continue;
        };
        if crate::patch::token(goal, detail, &previous)? != token {
            continue;
        }
        tx.execute(
            "UPDATE cycle_intents SET token=? WHERE goal=? AND expected IS NOT NULL",
            params![crate::patch::token(goal, detail, &salt)?, goal],
        )?;
        transitions::record(tx, id, goal, State::Review, "operation_uncertain")?;
    }
    tx.execute(
        "UPDATE projects SET approval_salt=? WHERE id=?",
        params![salt, id],
    )?;
    Ok(())
}
