//! Durable diagnostic tasks. A task UUID is the idempotency key within a project.
//! The host owns the only connection and serializes state transitions.
use anyhow::{Result, ensure};
use legion_protocol::ErrorCode;
use legion_protocol::Reply;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use uuid::Uuid;
pub struct Journal(Connection);

impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "foreign_keys", true)?;
        // Upgrade existing triggers and recover unfinished jobs atomically.
        let tx = db.transaction()?;
        tx.execute_batch("
 CREATE TABLE IF NOT EXISTS jobs(project TEXT, task TEXT, thread TEXT NOT NULL, state TEXT NOT NULL, PRIMARY KEY(project,task));
 CREATE TABLE IF NOT EXISTS events(seq INTEGER PRIMARY KEY, project TEXT, task TEXT, state TEXT NOT NULL, time_ms INTEGER NOT NULL, FOREIGN KEY(project,task) REFERENCES jobs);
 CREATE INDEX IF NOT EXISTS active_jobs ON jobs(state);
 CREATE INDEX IF NOT EXISTS cursor ON events(project,task,seq);
 DROP TRIGGER IF EXISTS created;
 DROP TRIGGER IF EXISTS changed;
 CREATE TRIGGER created AFTER INSERT ON jobs BEGIN
 INSERT INTO events(project,task,state,time_ms) VALUES(NEW.project,NEW.task,NEW.state,CAST(unixepoch('subsec')*1000 AS INTEGER));
 SELECT CASE WHEN changes() <> 1 THEN RAISE(ABORT,'missing job event') END;
 END;
 CREATE TRIGGER changed AFTER UPDATE OF state ON jobs WHEN NEW.state<>OLD.state BEGIN
 INSERT INTO events(project,task,state,time_ms) VALUES(NEW.project,NEW.task,NEW.state,CAST(unixepoch('subsec')*1000 AS INTEGER));
 SELECT CASE WHEN changes() <> 1 THEN RAISE(ABORT,'missing job event') END;
 END;
 UPDATE jobs SET state='interrupted' WHERE state IN ('running','checking');")?;
        tx.commit()?;
        Ok(Self(db))
    }
    pub fn start(&self, project: Uuid, thread: Uuid, task: Uuid) -> Result<Reply> {
        let args = params![project.to_string(), task.to_string(), thread.to_string()];
        if self.0.execute(
            "INSERT INTO jobs VALUES(?,?,?,'running') ON CONFLICT(project,task) DO NOTHING",
            args,
        )? == 1
        {
            return Ok(Reply::Accepted { duplicate: false });
        }
        if !self
            .0
            .prepare("SELECT 1 FROM jobs WHERE project=? AND task=? AND thread=?")?
            .exists(args)?
        {
            return Ok(Reply::error(ErrorCode::TaskConflict));
        }
        Ok(Reply::Accepted { duplicate: true })
    }
    /// Only acknowledges a completed SQLite diagnostic. This never approves a project patch.
    pub fn acknowledge(&self, project: Uuid, task: Uuid) -> Result<Reply> {
        let changed = self.0.execute(
            "UPDATE jobs SET state='acknowledged' WHERE project=? AND task=? AND state='completed'",
            params![project.to_string(), task.to_string()],
        )?;
        Ok(if changed == 1 {
            Reply::Accepted { duplicate: false }
        } else {
            Reply::error(ErrorCode::NotCompleted)
        })
    }
    pub fn cancel(&self, project: Uuid, task: Uuid) -> Result<Reply> {
        let n = self.0.execute(
            "UPDATE jobs SET state='cancelled'
             WHERE project=? AND task=? AND state IN ('running','checking')",
            params![project.to_string(), task.to_string()],
        )?;
        Ok(if n == 1 {
            Reply::Accepted { duplicate: false }
        } else {
            Reply::error(ErrorCode::NotActive)
        })
    }
    pub fn tick(&self) -> Result<bool> {
        let checking = self
            .0
            .prepare("SELECT 1 FROM jobs WHERE state='checking'")?
            .exists([])?;
        if checking {
            let integrity: String = self
                .0
                .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
            self.0.execute(
                "UPDATE jobs SET state=? WHERE state='checking'",
                [if integrity == "ok" {
                    "completed"
                } else {
                    "failed"
                }],
            )?;
        }
        Ok(self
            .0
            .execute("UPDATE jobs SET state='checking' WHERE state='running'", [])?
            != 0)
    }
    pub fn next(&self, project: Uuid, task: Uuid, after: u64) -> Result<Option<Reply>> {
        ensure!(after <= i64::MAX as u64, "Cursor inválido");
        let row = self
            .0
            .query_row(
                "SELECT j.thread,e.seq,e.time_ms,e.state,j.state,
             (SELECT COALESCE(max(seq),0) FROM events m WHERE m.project=j.project AND m.task=j.task)
             FROM jobs j LEFT JOIN events e
               ON j.project=e.project AND j.task=e.task AND e.seq>?
             WHERE j.project=? AND j.task=? ORDER BY e.seq LIMIT 1",
                params![after, project.to_string(), task.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<u64>>(1)?,
                        r.get::<_, Option<u64>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, u64>(5)?,
                    ))
                },
            )
            .optional()?;
        Ok(match row {
            None => Some(Reply::error(ErrorCode::UnknownTask)),
            Some((.., last)) if after > last => Some(Reply::error(ErrorCode::InvalidCursor)),
            Some((thread, Some(seq), Some(time_ms), Some(state), _, _)) => Some(Reply::Event {
                project,
                thread: thread.parse()?,
                task,
                seq,
                time_ms,
                state,
            }),
            Some((_, _, _, _, s, _)) if matches!(s.as_str(), "running" | "checking") => None,
            _ => Some(Reply::End),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignored_events_abort_start_cancel_and_recovery() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("journal.db");
        let (project, thread, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let journal = Journal::open(&path)?;
        let fault = "CREATE TRIGGER skip BEFORE INSERT ON events BEGIN SELECT RAISE(IGNORE); END;";
        journal.0.execute_batch(fault)?;
        assert!(journal.start(project, thread, task).is_err());
        journal.0.execute_batch("DROP TRIGGER skip")?;
        assert!(matches!(
            journal.start(project, thread, task)?,
            Reply::Accepted { duplicate: false }
        ));
        journal.0.execute_batch(fault)?;
        assert!(journal.cancel(project, task).is_err());
        drop(journal);
        assert!(Journal::open(&path).is_err());
        let db = Connection::open(&path)?;
        let state: String = db.query_row("SELECT state FROM jobs", [], |row| row.get(0))?;
        assert_eq!(state, "running");
        db.execute_batch("DROP TRIGGER skip")?;
        drop(db);
        let journal = Journal::open(&path)?;
        let events: String = journal.0.query_row(
            "SELECT group_concat(state, ',' ORDER BY seq) FROM events",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(events, "running,interrupted");
        Ok(())
    }
}
