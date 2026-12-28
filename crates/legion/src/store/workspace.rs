//! Cursor reads on the host's leased catalog connection.
use super::{Connection, Event, Goal, State, Store, read_goal};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use std::{fmt, path::Path};
use uuid::Uuid;

pub struct GoalStatus {
    pub state: State,
    pub last_seq: i64,
    pub retry_at: Option<i64>,
    pub phase: Option<String>,
    pub approved: bool,
    pub applying: bool,
    pub uncertain: bool,
}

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

    /// One project-scoped snapshot. No prompts, patches or provider output.
    pub fn goal_status(&self, id: i64) -> Result<GoalStatus> {
        Ok(self
            .db
            .query_row(
                "SELECT g.state,COALESCE((SELECT MAX(seq) FROM events WHERE goal=g.id),0),
            q.wake,c.phase,i.goal IS NOT NULL,i.expected IS NOT NULL,
            i.expected IS NOT NULL AND COALESCE((SELECT detail FROM events WHERE goal=g.id ORDER BY seq DESC LIMIT 1)='operation_uncertain',0)
            FROM goals g LEFT JOIN quota_schedule q ON q.goal=g.id
            LEFT JOIN cycle_checkpoints c ON c.goal=g.id LEFT JOIN cycle_intents i ON i.goal=g.id
            WHERE g.project=? AND g.id=?",
                params![self.project, id],
                |row| {
                    Ok(GoalStatus {
                        state: State::from_db(row.get(0)?)?,
                        last_seq: row.get(1)?,
                        retry_at: row.get(2)?,
                        phase: row.get(3)?,
                        approved: row.get(4)?,
                        applying: row.get(5)?,
                        uncertain: row.get(6)?,
                    })
                },
            )
            .optional()?
            .ok_or(GoalError::Missing)?)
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
