//! Cursor reads on the host's leased catalog connection.
use super::{Event, Goal, State, Store, read_goal};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use std::{fmt, path::Path};
use uuid::Uuid;

pub(super) fn uuid(row: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<Uuid> {
    row.get::<_, String>(i)?.parse().map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}
pub(super) fn thread(row: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<Option<Uuid>> {
    if row.get_ref(i)? == rusqlite::types::ValueRef::Null {
        Ok(None)
    } else {
        uuid(row, i).map(Some)
    }
}

/// Only project the user task from an execution label. Its key, context
/// and routing policy are private and must still match exactly on replay.
#[derive(Default)]
struct Description {
    objective: String,
    hosted: bool,
    team: bool,
    metered: bool,
}

fn description(kind: &str, text: String) -> Description {
    if kind == "cycle" {
        let hosted = text.starts_with("host-v1:");
        let label = text.strip_prefix("host-v1:").unwrap_or(&text);
        if let Ok(parts) = serde_json::from_str::<serde_json::Value>(label)
            && let Some(task) = parts[0]["task"].as_str()
        {
            return Description {
                objective: task.to_owned(),
                hosted,
                team: hosted && parts[1]["mode"] == "team" && parts[0]["reviewer"].is_null(),
                metered: !parts[0]["quota"].is_null(),
            };
        }
        if hosted {
            return Description {
                hosted,
                ..Default::default()
            };
        }
    }
    Description {
        objective: text,
        ..Default::default()
    }
}

pub(super) fn public_goal(row: &rusqlite::Row<'_>) -> rusqlite::Result<Goal> {
    let mut goal = read_goal(row)?;
    goal.objective = description(&row.get::<_, String>(3)?, goal.objective).objective;
    Ok(goal)
}

pub struct GoalStatus {
    pub uuid: Uuid,
    pub thread: Option<Uuid>,
    pub objective: String,
    pub kind: String,
    pub hosted: bool,
    pub team: bool,
    pub metered: bool,
    pub events: u64,
    pub completed: Option<u64>,
    pub total: Option<u64>,
    pub quota_calls: u64,
    pub reserve_protected: bool,
    pub state: State,
    pub last_seq: i64,
    pub retry_at: Option<i64>,
    pub phase: Option<String>,
    pub approved: bool,
    pub applying: bool,
    pub uncertain: bool,
    pub receipt_unavailable: bool,
}

#[derive(Debug)]
pub enum GoalError {
    Conflict,
    Missing,
    InvalidTransition,
    UnknownThread,
}
impl fmt::Display for GoalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Conflict => "Clave ya usada con otro objetivo",
            Self::UnknownThread => "Hilo ajeno o inexistente",
            Self::Missing => "Objetivo ajeno o inexistente",
            Self::InvalidTransition => "Transición no permitida",
        })
    }
}
impl std::error::Error for GoalError {}

impl Store {
    pub fn register_project(&mut self, root: &Path) -> Result<Uuid> {
        // Registration is not selection. Preserve the active project only on success.
        let previous = std::mem::take(&mut self.project);
        let root = root.canonicalize()?;
        ensure!(root.is_dir(), "La raíz debe ser un directorio");
        let tx = self
            .db
            .transaction_with_behavior(super::TransactionBehavior::Immediate)?;
        let id =
            super::identity::register(&tx, root.to_str().context("Ruta no válida")?)?.parse()?;
        tx.commit()?;
        self.project = previous;
        Ok(id)
    }

    pub fn next_project(&self, after: Option<Uuid>) -> Result<Option<(Uuid, String)>> {
        let mut stmt=self.db.prepare("SELECT id FROM projects WHERE root IS NOT NULL AND binding IS NOT NULL AND id>? ORDER BY id")?;
        let mut rows = stmt.query([after.map(|id| id.to_string()).unwrap_or_default()])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            match super::identity::verified_root(&self.db, &id) {
                Ok(root) => {
                    return Ok(Some((
                        id.parse()?,
                        root.to_str().context("Ruta no válida")?.to_owned(),
                    )));
                }
                Err(e) if e.is::<super::ProjectIdentityConflict>() => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(None)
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
        super::identity::verified_root(&self.db, &id)?;
        self.project = id;
        Ok(true)
    }

    pub fn add_once(&mut self, key: &str, objective: &str) -> Result<(Goal, bool)> {
        self.add_in_thread(key, objective, None)
    }

    pub fn add_in_thread(
        &mut self,
        key: &str,
        objective: &str,
        thread: Option<Uuid>,
    ) -> Result<(Goal, bool)> {
        self.create(objective, Some(key), "manual", State::Queued, thread)
    }

    pub fn thread_cycle(&self, thread: Uuid) -> Result<Option<i64>> {
        self.cycle_root()?;
        Ok(self
            .db
            .query_row(
                "SELECT g.id FROM goals g JOIN goal_links l ON l.goal=g.id AND l.project=g.project
             WHERE g.project=? AND l.thread=? AND g.kind='cycle' ORDER BY g.id DESC LIMIT 1",
                params![self.project, thread.to_string()],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn next_goal(&self, after: i64) -> Result<Option<Goal>> {
        self.cycle_root()?;
        Ok(self
            .db
            .query_row(
                "SELECT id,objective,state,kind FROM goals WHERE project=? AND id>? ORDER BY id LIMIT 1",
                params![self.project, after],
                public_goal,
            )
            .optional()?)
    }

    pub fn goal_text(&self, id: i64, identity: Uuid) -> Result<String> {
        self.cycle_root()?;
        Ok(self
            .db
            .query_row(
                "SELECT g.kind,g.objective FROM goals g JOIN goal_links l ON l.goal=g.id
            WHERE g.project=? AND g.id=? AND l.uuid=?",
                params![self.project, id, identity.to_string()],
                |r| Ok(description(&r.get::<_, String>(0)?, r.get(1)?).objective),
            )
            .optional()?
            .ok_or(GoalError::Missing)?)
    }

    /// The cursor and counters describe the same SQLite snapshot. Never expose
    /// checkpoint payloads, prompt context, review tokens or provider output.
    pub fn goal_status(&self, id: i64) -> Result<GoalStatus> {
        self.cycle_root()?;
        let sql = "SELECT g.state,COALESCE((SELECT MAX(seq) FROM events WHERE goal=g.id),0),
            CASE WHEN g.state='paused' AND c.phase='quota' THEN q.wake END,
            c.phase,i.goal IS NOT NULL,i.expected IS NOT NULL,
            CASE WHEN i.expected IS NOT NULL THEN
                (SELECT CASE WHEN detail IN ('operation_uncertain','receipt_unavailable') THEN detail END
                 FROM events WHERE goal=g.id ORDER BY seq DESC LIMIT 1) END,
            l.uuid,l.thread,g.kind,g.objective,
            (SELECT COUNT(*) FROM events WHERE goal=g.id),COALESCE(q.calls,0),
            CASE WHEN json_valid(c.payload) THEN json_array_length(c.payload,'$.completed')
                 WHEN json_valid(q.payload) THEN json_array_length(q.payload,'$.stage.completed') END,
            CASE WHEN json_valid(c.payload) THEN json_array_length(c.payload,'$.plan.tasks')
                 WHEN json_valid(q.payload) THEN json_array_length(q.payload,'$.stage.plan.tasks') END,
            CASE WHEN g.state='paused' AND c.phase='quota' THEN
              (SELECT detail GLOB 'Cuota · reserva protegida · *' FROM events WHERE goal=g.id ORDER BY seq DESC LIMIT 1)
            END
            FROM goals g JOIN goal_links l ON l.goal=g.id LEFT JOIN quota_schedule q ON q.goal=g.id
            LEFT JOIN cycle_checkpoints c ON c.goal=g.id LEFT JOIN cycle_intents i ON i.goal=g.id
            WHERE g.project=? AND g.id=?";
        Ok(self
            .db
            .query_row(sql, params![self.project, id], |row| {
                let kind: String = row.get(9)?;
                let Description {
                    objective,
                    hosted,
                    team,
                    metered,
                } = description(&kind, row.get(10)?);
                let incident: Option<String> = row.get(6)?;
                Ok(GoalStatus {
                    state: State::from_db(row.get(0)?)?,
                    last_seq: row.get(1)?,
                    reserve_protected: row.get::<_, Option<bool>>(15)?.unwrap_or(false),
                    retry_at: row.get(2)?,
                    phase: row.get(3)?,
                    approved: row.get(4)?,
                    applying: row.get(5)?,
                    uncertain: incident.is_some(),
                    receipt_unavailable: incident.as_deref() == Some("receipt_unavailable"),
                    uuid: uuid(row, 7)?,
                    thread: thread(row, 8)?,
                    kind,
                    objective,
                    hosted,
                    team,
                    metered,
                    events: row.get(11)?,
                    quota_calls: row.get(12)?,
                    completed: row.get(13)?,
                    total: row.get(14)?,
                })
            })
            .optional()?
            .ok_or(GoalError::Missing)?)
    }

    pub fn next_event(&self, goal: i64, after: i64) -> Result<Option<Event>> {
        self.cycle_root()?;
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
