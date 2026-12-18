//! Cursor reads on the host's leased catalog connection.
use super::{Connection, Event, Goal, State, Store, read_goal};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use std::{fmt, path::Path};
use uuid::Uuid;

#[derive(Debug)]
pub enum GoalError {
    Conflict,
    Missing,
    InvalidTransition,
}
impl fmt::Display for GoalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Conflict => "Clave ya usada con otro objetivo",
            Self::Missing => "Objetivo ajeno o inexistente",
            Self::InvalidTransition => "Transición no permitida",
        })
    }
}
impl std::error::Error for GoalError {}

pub(super) fn register(db: &Connection, root: &str) -> Result<String> {
    db.execute(
        "INSERT INTO projects(id,root) VALUES(?,?) ON CONFLICT(root) DO NOTHING",
        params![Uuid::new_v4().to_string(), root],
    )?;
    Ok(db.query_row("SELECT id FROM projects WHERE root=?", [root], |r| r.get(0))?)
}

impl Store {
    pub fn register_project(&mut self, root: &Path) -> Result<Uuid> {
        let root = root.canonicalize()?;
        ensure!(root.is_dir(), "La raíz debe ser un directorio");
        let tx = self.db.transaction()?;
        let id = register(&tx, root.to_str().context("Ruta no válida")?)?.parse()?;
        tx.commit()?;
        Ok(id)
    }

    pub fn next_project(&self, after: Option<Uuid>) -> Result<Option<(Uuid, String)>> {
        let row: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT id,root FROM projects WHERE id>? ORDER BY id LIMIT 1",
                [after.map(|id| id.to_string()).unwrap_or_default()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(id, root)| Ok((id.parse()?, root))).transpose()
    }

    pub fn select_project(&mut self, project: Uuid) -> Result<bool> {
        self.project.clear();
        let id = project.to_string();
        if !self
            .db
            .prepare_cached("SELECT 1 FROM projects WHERE id=?")?
            .exists([&id])?
        {
            return Ok(false);
        }
        self.project = id;
        Ok(true)
    }

    pub fn add_once(&mut self, key: &str, objective: &str) -> Result<(Goal, bool)> {
        self.create(objective, Some(key), "manual", State::Queued)
    }

    pub fn next_goal(&self, after: i64) -> Result<Option<Goal>> {
        Ok(self
            .db
            .query_row(
                "SELECT id,objective,state FROM goals WHERE project=? AND id>? ORDER BY id LIMIT 1",
                params![self.project, after],
                read_goal,
            )
            .optional()?)
    }

    pub fn next_event(&self, goal: i64, after: i64) -> Result<Option<Event>> {
        let row = self
            .db
            .query_row(
                "SELECT e.seq,e.created,e.state,e.detail FROM goals g LEFT JOIN events e
            ON e.goal=g.id AND e.seq>? WHERE g.project=? AND g.id=? ORDER BY e.seq LIMIT 1",
                params![after, self.project, goal],
                |r| {
                    let Some(seq) = r.get::<_, Option<i64>>(0)? else {
                        return Ok(None);
                    };
                    Ok(Some(Event {
                        seq,
                        created: r.get(1)?,
                        state: r.get(2)?,
                        detail: r.get(3)?,
                    }))
                },
            )
            .optional()?;
        Ok(row.ok_or(GoalError::Missing)?)
    }
}
