//! Project-local conversations. No executable instructions, tokens or provider sessions.
use super::{Connection, Store, TransactionBehavior, params};
use anyhow::{Context, Result, ensure};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
mod decisions;
mod locks;
pub use decisions::{Decision, Notebook};
pub use locks::Writer;
use uuid::Uuid;

/// Closed vocabulary shared by local chat and the worker pipe. Never store provider diagnostics.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Length,
    Context,
    Timeout,
    Quota,
    Incomplete,
    InvalidResponse,
    ToolDenied,
    Provider,
    Worker,
}
impl std::fmt::Display for Cause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Chat {self:?}")
    }
}
impl std::error::Error for Cause {}
impl Cause {
    pub fn classify(err: &anyhow::Error) -> Self {
        use crate::cycle::Failure;
        if let Some(cause) = err.downcast_ref::<Self>() {
            return *cause;
        }
        match err.downcast_ref::<Failure>() {
            Some(Failure::Truncated) => Self::Length,
            Some(Failure::Quota) => Self::Quota,
            Some(Failure::Timeout) => Self::Timeout,
            Some(Failure::Context) => Self::Context,
            Some(_) => Self::InvalidResponse,
            None if err.is::<crate::cycle::Throttle>() => Self::Quota,
            None if err.is::<serde_json::Error>() => Self::InvalidResponse,
            None => Self::Provider,
        }
    }
    pub fn terminal(self) -> Body {
        match self {
            Self::Length => Body::Truncated,
            cause => Body::Failed { cause: Some(cause) },
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Draft {
    pub text: String,
    pub attachments: Vec<String>,
}
/// Local optimistic lock. Only the draft content travels in messages and exports.
#[derive(Serialize, Deserialize)]
pub struct StoredDraft {
    #[serde(flatten)]
    pub content: Draft,
    #[serde(default)]
    pub revision: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub source: String,
    pub relation: String,
    pub target: String,
    pub created: String,
    pub state: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Body {
    User {
        request: Uuid,
        provider: String,
        message: Draft,
        history: bool,
        shared_files: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context_digest: Option<String>,
        revision: Option<String>,
    },
    Recall {
        query: String,
        sources: Vec<Source>,
    },
    Delta {
        text: String,
    },
    Completed,
    Interrupted,
    Cancelled,
    Truncated,
    Failed {
        // Old logs recorded only the terminal kind.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cause: Option<Cause>,
    },
    Compact {
        summary: String,
    },
    Clear,
    Archive,
    Unarchive,
    Tool {
        name: String,
        output: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub seq: i64,
    pub created: String,
    pub body: Body,
}
#[derive(Serialize, Deserialize)]
pub struct Session {
    pub id: Uuid,
    pub title: String,
    pub draft: Draft,
    pub events: Vec<Entry>,
}
fn active(body: &Body) -> bool {
    matches!(
        body,
        Body::User { .. } | Body::Recall { .. } | Body::Delta { .. } | Body::Tool { .. }
    )
}
fn validate(prev: Option<&Body>, next: &Body) -> Result<()> {
    validate_transition(prev, next, serde_json::to_vec(next)?.len())
}
fn validate_transition(prev: Option<&Body>, next: &Body, bytes: usize) -> Result<()> {
    let running = prev.is_some_and(active);
    ensure!(
        match next {
            Body::Unarchive => matches!(prev, Some(Body::Archive)),
            _ if matches!(prev, Some(Body::Archive)) => false,
            Body::Archive => !running,
            Body::Tool { name, .. } => running && !name.trim().is_empty(),
            Body::User { message, .. } => !running && !message.text.trim().is_empty(),
            Body::Clear | Body::Compact { .. } => !running,
            Body::Recall { .. } => matches!(prev, Some(Body::User { .. })),
            Body::Delta { text } => running && !text.is_empty(),
            Body::Completed => matches!(prev, Some(Body::Delta { .. })),
            _ => running,
        },
        "Transición de conversación inválida o turno detenido"
    );
    ensure!(bytes <= 12_288, "Evento de chat demasiado grande");
    Ok(())
}
impl Session {
    pub fn running(&self) -> bool {
        self.events.last().is_some_and(|e| active(&e.body))
    }
    /// Only completed exchanges since the last context boundary enter a new prompt.
    pub fn context(&self) -> Vec<(String, String)> {
        let mut history = Vec::new();
        let mut user = String::new();
        let mut answer = String::new();
        for e in &self.events {
            match &e.body {
                Body::Compact { summary } => history = vec![("summary".into(), summary.clone())],
                Body::Clear => history.clear(),
                Body::User { message, .. } => {
                    user = message.text.clone();
                    answer.clear();
                }
                Body::Delta { text } => answer.push_str(text),
                Body::Completed => {
                    history.push(("user".into(), std::mem::take(&mut user)));
                    history.push(("assistant".into(), std::mem::take(&mut answer)));
                }
                _ => {}
            }
        }
        history
    }
}
fn append(db: &Connection, project: &str, id: Uuid, body: &Body) -> Result<()> {
    let key = params![project, id.to_string()];
    let previous=db.query_row("SELECT seq,body FROM chat_events WHERE project=? AND session=? ORDER BY seq DESC LIMIT 1",key,
        |r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?;
    let (seq, prev) = match previous {
        Some((seq, raw)) => (seq, Some(serde_json::from_str(&raw)?)),
        None => (0, None),
    };
    validate(prev.as_ref(), body)?;
    db.execute(
        "INSERT INTO chat_events(project,session,seq,body) VALUES(?,?,?,?)",
        params![
            project,
            id.to_string(),
            seq + 1,
            serde_json::to_string(body)?
        ],
    )?;
    Ok(())
}

pub(super) fn restore(db: &Connection, project: &str, s: &Session) -> Result<()> {
    insert_session(db, project, s, Uuid::new_v4())
}

fn insert_session(db: &Connection, project: &str, s: &Session, revision: Uuid) -> Result<()> {
    ensure!(
        !s.title.trim().is_empty() && s.title.len() <= 256,
        "Título inválido"
    );
    ensure!(
        serde_json::to_vec(&s.draft)?.len() <= 10240,
        "Borrador demasiado grande"
    );
    db.execute(
        "INSERT INTO chat_sessions VALUES(?,?,?,?)",
        params![
            project,
            s.id.to_string(),
            s.title,
            serde_json::to_string(&StoredDraft {
                content: s.draft.clone(),
                revision
            })?
        ],
    )?;
    let mut previous = None;
    let mut insert = db.prepare("INSERT INTO chat_events VALUES(?,?,?,?,?)")?;
    for (i, e) in s.events.iter().enumerate() {
        ensure!(e.seq == i as i64 + 1, "Secuencia de chat incorrecta");
        ensure!(
            serde_json::to_vec(&e.created)?.len() <= 128,
            "Fecha inválida"
        );
        validate(previous, &e.body)?;
        insert.execute(params![
            project,
            s.id.to_string(),
            e.seq,
            e.created,
            serde_json::to_string(&e.body)?
        ])?;
        previous = Some(&e.body);
    }
    if s.running() {
        append(db, project, s.id, &Body::Interrupted)?;
    }
    Ok(())
}

// Validate the local history one event at a time, then copy the same
// snapshot in SQLite. Never duplicate the draft or an active writer.
fn fork_history(db: &Connection, project: &str, source: Uuid, id: Uuid) -> Result<()> {
    let source = source.to_string();
    let draft: String = db
        .query_row(
            "SELECT draft FROM chat_sessions WHERE project=? AND id=?",
            params![project, source],
            |row| row.get(0),
        )
        .optional()?
        .context("Hilo ausente en este proyecto")?;
    serde_json::from_str::<Draft>(&draft)?;
    let mut previous = None;
    let mut count = 0;
    {
        let mut stmt = db.prepare(
            "SELECT seq,created,body FROM chat_events WHERE project=? AND session=? ORDER BY seq",
        )?;
        let mut rows = stmt.query(params![project, source])?;
        while let Some(row) = rows.next()? {
            count += 1;
            ensure!(
                row.get::<_, usize>(0)? == count,
                "Secuencia de chat incorrecta"
            );
            let created = row.get_ref(1)?.as_str()?;
            ensure!(serde_json::to_vec(created)?.len() <= 128, "Fecha inválida");
            let raw = row.get_ref(2)?.as_str()?;
            let body = serde_json::from_str(raw)?;
            validate_transition(previous.as_ref(), &body, raw.len())?;
            previous = Some(body);
        }
    }
    let copied = db.execute(
        "INSERT INTO chat_events(project,session,seq,created,body)
         SELECT project,?,seq,created,body FROM chat_events WHERE project=? AND session=? ORDER BY seq",
        params![id.to_string(),project,source]
    )?;
    ensure!(copied == count, "Bifurcación incompleta");
    if previous.as_ref().is_some_and(active) {
        append(db, project, id, &Body::Interrupted)?;
    }
    Ok(())
}

fn read_draft(db: &Connection, project: &str, id: Uuid) -> Result<StoredDraft> {
    let raw: String = db
        .query_row(
            "SELECT draft FROM chat_sessions s WHERE project=? AND id=?
        AND COALESCE((SELECT json_extract(body,'$.kind') FROM chat_events
        WHERE project=s.project AND session=s.id ORDER BY seq DESC LIMIT 1),'')!='archive'",
            params![project, id.to_string()],
            |r| r.get(0),
        )
        .optional()?
        .context("Hilo archivado o ausente")?;
    Ok(serde_json::from_str(&raw)?)
}

fn write_draft(db: &Connection, project: &str, id: Uuid, d: &Draft) -> Result<Uuid> {
    let revision = Uuid::new_v4();
    let raw = serde_json::to_string(&StoredDraft {
        content: d.clone(),
        revision,
    })?;
    ensure!(
        db.execute(
            "UPDATE chat_sessions SET draft=? WHERE project=? AND id=?",
            params![raw, project, id.to_string()]
        )? == 1,
        "Hilo ausente"
    );
    Ok(revision)
}

impl Store {
    pub fn threads(&self) -> Result<Vec<(Uuid, String)>> {
        self.cycle_root()?;
        let mut q = self
            .db
            .prepare("SELECT id,title FROM chat_sessions WHERE project=? ORDER BY title,id")?;
        let rows = q.query_map([&self.project], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (id, title) = row?;
            Ok((id.parse()?, title))
        })
        .collect()
    }
    /// One row per frame, even for long histories. Keep archived threads in exports.
    pub fn thread_next(
        &self,
        after: Option<Uuid>,
        archived: bool,
    ) -> Result<Option<(Uuid, String)>> {
        self.cycle_root()?;
        let row = self
            .db
            .query_row(
                "SELECT id,title FROM chat_sessions s WHERE project=?1 AND id>?2
             AND COALESCE((SELECT json_extract(body,'$.kind') FROM chat_events
             WHERE project=s.project AND session=s.id ORDER BY seq DESC LIMIT 1),'')='archive' IS ?3
             ORDER BY id LIMIT 1",
                params![
                    self.project,
                    after.map(|k| k.to_string()).unwrap_or_default(),
                    archived
                ],
                |r| Ok((r.get::<_, String>(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(id, title)| Ok((id.parse()?, title))).transpose()
    }
    pub fn thread_info(&self, id: Uuid) -> Result<Option<(String, StoredDraft, i64, bool)>> {
        self.cycle_root()?;
        let row = self.db.query_row(
            "SELECT title,draft,COALESCE(e.seq,0),COALESCE(json_extract(e.body,'$.kind'),'')='archive'
             FROM chat_sessions s LEFT JOIN chat_events e ON e.project=s.project AND e.session=s.id
             AND e.seq=(SELECT max(seq) FROM chat_events WHERE project=s.project AND session=s.id)
             WHERE s.project=? AND s.id=?",params![self.project,id.to_string()],
            |r|Ok((r.get(0)?,r.get::<_,String>(1)?,r.get(2)?,r.get(3)?))).optional()?;
        row.map(|(t, d, s, a)| Ok((t, serde_json::from_str(&d)?, s, a)))
            .transpose()
    }
    pub fn chat_next(&self, id: Uuid, after: i64) -> Result<Option<Entry>> {
        self.cycle_root()?;
        ensure!(after >= 0, "Cursor inválido");
        let row=self.db.query_row("SELECT seq,created,body FROM chat_events WHERE project=? AND session=? AND seq>? ORDER BY seq LIMIT 1",
            params![self.project,id.to_string(),after],|r|Ok((r.get(0)?,r.get(1)?,r.get::<_,String>(2)?))).optional()?;
        row.map(|(seq, created, raw)| {
            Ok(Entry {
                seq,
                created,
                body: serde_json::from_str(&raw)?,
            })
        })
        .transpose()
    }
    pub fn chat_request(&self, id: Uuid, key: Uuid) -> Result<Option<Entry>> {
        self.cycle_root()?;
        let seq=self.db.query_row("SELECT seq FROM chat_events WHERE project=? AND session=? AND json_extract(body,'$.kind')='user' AND json_extract(body,'$.request')=?",
            params![self.project,id.to_string(),key.to_string()],|r|r.get::<_,i64>(0)).optional()?;
        match seq {
            Some(s) => self.chat_next(id, s - 1),
            None => Ok(None),
        }
    }
    /// Called once under the profile lease before accepting work from any project.
    pub fn recover_chats(&mut self) -> Result<usize> {
        #[cfg(unix)]
        let _ = self.prune_chat_locks();
        let tx = self.db.unchecked_transaction()?;
        let rows = {
            let mut q=tx.prepare("SELECT project,id FROM chat_sessions s WHERE
             (SELECT json_extract(body,'$.kind') FROM chat_events WHERE project=s.project AND session=s.id
             ORDER BY seq DESC LIMIT 1) IN ('user','recall','delta','tool')")?;
            q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut recovered = 0;
        for (project, id) in rows {
            match super::identity::verified_root(&tx, &project) {
                Ok(_) => {}
                Err(e) if e.is::<super::ProjectIdentityConflict>() => continue,
                Err(e) => return Err(e),
            }
            let id = id.parse()?;
            // The profile lease already excludes new CLI writers. IPC-only
            // sessions have no sidecar and recovery must not create one.
            let _guard = match self.chat_lock(&project, id, false) {
                Ok(None) => continue,
                Ok(guard) => guard,
                Err(e)
                    if e.downcast_ref::<std::io::Error>()
                        .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) =>
                {
                    None
                }
                Err(e) => return Err(e),
            };
            append(&tx, &project, id, &Body::Interrupted)?;
            recovered += 1;
        }
        tx.commit()?;
        Ok(recovered)
    }
    /// Target the latest 500 events, extending back to include the first turn's user.
    pub fn chat_replay_after(&self, id: Uuid, last: i64) -> Result<i64> {
        self.cycle_root()?;
        if last <= 500 {
            return Ok(0);
        }
        Ok(self.db.query_row(
            "SELECT COALESCE(MAX(seq)-1,0) FROM chat_events WHERE project=? AND session=?
             AND seq<=? AND json_extract(body,'$.kind') IN ('user','clear','compact')",
            params![self.project, id.to_string(), last - 499],
            |r| r.get(0),
        )?)
    }
    pub fn active_request(&self, id: Uuid) -> Result<Option<Uuid>> {
        if !self.responding(id)? {
            return Ok(None);
        }
        let raw:String=self.db.query_row("SELECT json_extract(body,'$.request') FROM chat_events WHERE project=? AND session=? AND json_extract(body,'$.kind')='user' ORDER BY seq DESC LIMIT 1",params![self.project,id.to_string()],|r|r.get(0))?;
        Ok(Some(raw.parse()?))
    }
    pub fn responding(&self, id: Uuid) -> Result<bool> {
        self.cycle_root()?;
        let raw=self.db.query_row("SELECT body FROM chat_events WHERE project=? AND session=? ORDER BY seq DESC LIMIT 1",params![self.project,id.to_string()],|r|r.get::<_,String>(0)).optional()?;
        Ok(raw
            .map(|s| serde_json::from_str::<Body>(&s))
            .transpose()?
            .as_ref()
            .is_some_and(active))
    }
    /// Fetch only recent, complete exchanges. Never truncate the middle of a turn.
    pub fn chat_history(&self, id: Uuid) -> Result<Vec<(String, String)>> {
        self.history_window(id, &[])
    }

    /// Keep the same bounded context window and clear/compact boundaries as full history.
    pub fn history_window(&self, id: Uuid, selected: &[Uuid]) -> Result<Vec<(String, String)>> {
        self.cycle_root()?;
        // Scan backwards by content, not by serialized frame count. Only a
        // completed turn contributes text. Never send a partial answer.
        let mut query = self.db.prepare(
            "SELECT body FROM chat_events WHERE project=? AND session=? ORDER BY seq DESC",
        )?;
        let mut rows = query.query(params![self.project, id.to_string()])?;
        let mut history = Vec::new();
        let mut fragments = Vec::new();
        let mut completed = false;
        let mut remaining = 65536usize;
        let mut found = 0;
        while let Some(row) = rows.next()? {
            let body: Body = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
            let cost = match &body {
                Body::Delta { text } => text.len(),
                Body::User { message, .. } => message.text.len(),
                Body::Compact { summary } => summary.len(),
                _ => 1,
            };
            let Some(left) = remaining.checked_sub(cost.max(1)) else {
                break;
            };
            remaining = left;
            match body {
                Body::Clear => break,
                Body::Compact { summary } => {
                    if selected.is_empty() {
                        history.push(("summary".into(), summary));
                    }
                    break;
                }
                Body::Completed => completed = true,
                Body::Delta { text } if completed => fragments.push(text),
                Body::User {
                    request, message, ..
                } => {
                    if completed && (selected.is_empty() || selected.contains(&request)) {
                        fragments.reverse();
                        history.push(("assistant".into(), fragments.concat()));
                        history.push(("user".into(), message.text));
                        found += 1;
                        if found == selected.len() {
                            break;
                        }
                    }
                    completed = false;
                    fragments.clear();
                }
                _ => {}
            }
        }
        ensure!(
            selected.is_empty() || found == selected.len(),
            "invalid turn selection"
        );
        history.reverse();
        while serde_json::to_vec(&history)?.len() > 16384 {
            ensure!(selected.is_empty(), "selection too large");
            let count = if history[0].0 == "summary" { 1 } else { 2 };
            history.drain(..count);
        }
        Ok(history)
    }
    pub fn session(&self, id: Uuid) -> Result<Session> {
        self.cycle_root()?;
        let tx = self.db.unchecked_transaction()?;
        let (title, draft): (String, String) = tx
            .query_row(
                "SELECT title,draft FROM chat_sessions WHERE project=? AND id=?",
                params![self.project, id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .context("Hilo ausente en este proyecto")?;
        let mut q = tx.prepare(
            "SELECT seq,created,body FROM chat_events WHERE project=? AND session=? ORDER BY seq",
        )?;
        let rows = q.query_map(params![self.project, id.to_string()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
        })?;
        let mut events = vec![];
        for row in rows {
            let (seq, created, raw) = row?;
            events.push(Entry {
                seq,
                created,
                body: serde_json::from_str(&raw)?,
            });
        }
        drop(q);
        tx.commit()?;
        Ok(Session {
            id,
            title,
            draft: serde_json::from_str(&draft)?,
            events,
        })
    }
    pub fn new_thread(&mut self, title: String, from: Option<Uuid>) -> Result<Uuid> {
        self.cycle_root()?;
        let id = Uuid::new_v4();
        let tx = self.db.transaction()?;
        insert_session(
            &tx,
            &self.project,
            &Session {
                id,
                title,
                draft: Draft::default(),
                events: vec![],
            },
            Uuid::nil(),
        )?;
        if let Some(source) = from {
            fork_history(&tx, &self.project, source, id)?;
            tx.execute("INSERT INTO fact_threads SELECT project,fact,? FROM fact_threads WHERE project=? AND thread=?",params![id.to_string(),self.project,source.to_string()])?;
        }
        tx.commit()?;
        Ok(id)
    }
    /// None means another writer (or a send) advanced the draft since it was read.
    pub fn draft(&mut self, id: Uuid, d: &Draft, expected: Uuid) -> Result<Option<Uuid>> {
        self.cycle_root()?;
        ensure!(
            serde_json::to_vec(d)?.len() <= 10240,
            "Borrador demasiado grande"
        );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = read_draft(&tx, &self.project, id)?;
        if current.revision != expected {
            return Ok(None);
        }
        let revision = write_draft(&tx, &self.project, id, d)?;
        tx.commit()?;
        Ok(Some(revision))
    }
    pub fn delete_thread(&self, id: Uuid) -> Result<()> {
        let review = self.notebook(Some(id))?;
        let keep = review
            .decisions
            .iter()
            .filter(|d| !d.shared && !d.pending)
            .map(|d| d.id)
            .collect::<Vec<_>>();
        self.delete_reviewed(id, &review.confirmation, &keep)
    }
    // A crashed CLI releases this advisory lock. Never replay an unfinished request.
    pub fn writer(&mut self, id: Uuid) -> Result<Option<Writer>> {
        self.cycle_root()?;
        let Some(file) = self.chat_lock(&self.project, id, true)? else {
            return Ok(None);
        };
        if self.responding(id)? {
            self.chat_append(id, &Body::Interrupted)?;
        }
        Ok(Some(file))
    }
    pub fn chat_append(&mut self, id: Uuid, body: &Body) -> Result<()> {
        self.chat_append_from_draft(id, body, None)
    }
    /// A desktop send can add reviewed files to the saved draft. The local
    /// revision never enters the portable event or the provider prompt.
    pub fn chat_append_from_draft(
        &mut self,
        id: Uuid,
        body: &Body,
        expected: Option<Uuid>,
    ) -> Result<()> {
        self.cycle_root()?;
        let tx = rusqlite::Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        if matches!(body, Body::Archive) {
            ensure!(
                !self.thread_has_live_goal(id)?,
                super::GoalError::InvalidTransition
            );
        }
        append(&tx, &self.project, id, body)?;
        if let Body::User {
            message, provider, ..
        } = body
        {
            if provider != "cabra" {
                tx.execute(
                    "UPDATE facts SET excluded=0 WHERE project=? AND excluded=1",
                    [&self.project],
                )?;
            }
            let current = read_draft(&tx, &self.project, id)?;
            let clear = match expected {
                Some(rev) => {
                    current.revision == rev
                        && (current.content.text == message.text
                            || (message.text.starts_with("/computer ")
                                && current.content.text.trim() == message.text))
                        && current
                            .content
                            .attachments
                            .iter()
                            .all(|p| message.attachments.contains(p))
                }
                None => current.content == *message,
            };
            if clear {
                write_draft(&tx, &self.project, id, &Draft::default())?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn user(key: Uuid) -> Body {
        Body::User {
            request: key,
            provider: "cabra".into(),
            message: Draft {
                text: "hola".into(),
                attachments: vec![],
            },
            history: false,
            shared_files: false,
            context_digest: None,
            revision: None,
        }
    }

    #[test]
    fn history_uses_complete_turns_within_context_boundaries() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(&dir.path().join("db"), dir.path())?;
        let t = store.new_thread("history".into(), None)?;
        let old = Uuid::new_v4();
        let recent = Uuid::new_v4();
        for key in [old, recent] {
            store.chat_append(t, &user(key))?;
            for text in ["uno", " dos", " 🐐"] {
                store.chat_append(t, &Body::Delta { text: text.into() })?;
            }
            store.chat_append(t, &Body::Completed)?;
            if key == old {
                store.chat_append(
                    t,
                    &Body::Compact {
                        summary: "resumen".into(),
                    },
                )?;
            }
        }
        assert_eq!(store.chat_history(t)?, store.session(t)?.context());
        assert_eq!(store.history_window(t, &[recent])?[1].1, "uno dos 🐐");
        assert!(store.history_window(t, &[old]).is_err());
        assert!(store.history_window(t, &[recent, recent]).is_err());
        let large = Uuid::new_v4();
        store.chat_append(t, &user(large))?;
        for _ in 0..3 {
            store.chat_append(
                t,
                &Body::Delta {
                    text: "z".repeat(8192),
                },
            )?;
        }
        store.chat_append(t, &Body::Completed)?;
        assert!(store.history_window(t, &[large]).is_err());
        assert!(store.chat_history(t)?.is_empty());
        store.chat_append(t, &Body::Clear)?;
        assert!(store.history_window(t, &[recent]).is_err());
        Ok(())
    }

    #[test]
    fn fork_interrupts_only_the_copy_and_rolls_back_invalid_sources() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut s = Store::open(&dir.path().join("db"), dir.path())?;
        let src = s.new_thread("original".into(), None)?;
        s.chat_append(src, &user(Uuid::new_v4()))?;
        let copy = s.new_thread("copy".into(), Some(src))?;
        assert!(s.session(src)?.running());
        assert!(matches!(s.session(copy)?.events[1].body, Body::Interrupted));
        s.db.execute(
            "UPDATE chat_events SET seq=3 WHERE session=?",
            [src.to_string()],
        )?;
        for source in [src, Uuid::new_v4()] {
            assert!(s.new_thread("bad".into(), Some(source)).is_err());
        }
        assert_eq!(
            s.db.query_row("SELECT count(*) FROM chat_sessions", [], |row| row
                .get::<_, usize>(0))?,
            2
        );
        Ok(())
    }

    #[test]
    fn migrate_v7_preserves_existing_goals_and_creates_safety_copy() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("old.db");
        let mut store = Store::open(&path, dir.path())?;
        store.add("anterior", None)?;
        store.db.execute_batch(
            "DROP TABLE chat_events; DROP TABLE chat_sessions; PRAGMA user_version=7;",
        )?;
        let id = store.project_id().parse()?;
        drop(store);
        let mut store = Store::open_catalog(&path)?;
        store.resolve_project(id, dir.path(), crate::ProjectDecision::Bind)?;
        assert_eq!(store.list()?[0].objective, "anterior");
        store.new_thread("prueba".into(), None)?;
        let backup = std::fs::read_dir(dir.path())?
            .flatten()
            .find(|f| f.file_name().to_string_lossy().contains("pre-v7"))
            .unwrap();
        assert_eq!(
            Connection::open(backup.path())?
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?,
            7
        );
        Ok(())
    }

    #[test]
    fn archive_survives_portable_restore_with_sources_and_draft() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut s = Store::open(&dir.path().join("a.db"), dir.path())?;
        let id = s.new_thread("archivo".into(), None)?;
        s.chat_append(id, &user(Uuid::new_v4()))?;
        s.chat_append(
            id,
            &Body::Recall {
                query: "q".into(),
                sources: vec![Source {
                    source: "a".into(),
                    relation: "uses".into(),
                    target: "b".into(),
                    created: "t".into(),
                    state: "ok".into(),
                }],
            },
        )?;
        s.chat_append(
            id,
            &Body::Tool {
                name: "check".into(),
                output: "ok".into(),
            },
        )?;
        s.chat_append(
            id,
            &Body::Delta {
                text: "listo".into(),
            },
        )?;
        s.chat_append(id, &Body::Completed)?;
        s.draft(
            id,
            &Draft {
                text: "pendiente".into(),
                attachments: vec!["doc.md".into()],
            },
            Uuid::nil(),
        )?;
        s.chat_append(id, &Body::Archive)?;
        assert!(s.thread_next(None, false)?.is_none());
        assert!(s.chat_append(id, &user(Uuid::new_v4())).is_err());
        let data = s.export(false)?.remove(0).1;
        let mut restored = Store::open(&dir.path().join("b.db"), dir.path())?;
        restored.import(&data, "snapshot", false, || Ok(()))?;
        assert!(restored.select_project(data.id)?);
        assert_eq!(restored.thread_next(None, true)?.unwrap().0, id);
        assert_eq!(
            serde_json::to_value(restored.session(id)?)?,
            serde_json::to_value(s.session(id)?)?
        );
        restored.chat_append(id, &Body::Unarchive)?;
        let old = s.thread_info(id)?.unwrap().1.revision;
        assert!(!old.is_nil());
        assert_eq!(restored.draft(id, &Draft::default(), old)?, None);
        assert_eq!(restored.session(id)?.draft.text, "pendiente");
        assert_eq!(restored.session(id)?.context().len(), 2);
        Ok(())
    }

    #[test]
    fn legacy_drafts_and_errors_remain_readable() -> Result<()> {
        let d: StoredDraft = serde_json::from_str(r#"{"text":"old","attachments":[]}"#)?;
        assert!(d.revision.is_nil());
        assert_eq!(d.content.text, "old");
        let body: Body = serde_json::from_str(r#"{"kind":"failed"}"#)?;
        assert_eq!(body, Body::Failed { cause: None });
        let err: anyhow::Error = crate::cycle::Throttle(Some(30)).into();
        assert_eq!(Cause::classify(&err), Cause::Quota);
        Ok(())
    }

    #[test]
    fn interrupted_requests_are_not_replayed_or_included_in_context() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("db");
        let mut s = Store::open(&path, dir.path())?;
        let id = s.new_thread("prueba".into(), None)?;
        let key = Uuid::new_v4();
        s.chat_append(id, &user(key))?;
        s.chat_append(id, &Body::Delta { text: "a".into() })?;
        drop(s);
        let mut s = Store::open(&path, dir.path())?;
        assert_eq!(s.recover_chats()?, 1);
        assert_eq!(s.recover_chats()?, 0);
        assert!(s.session(id)?.context().is_empty());
        assert!(matches!(
            s.chat_next(id, 2)?.unwrap().body,
            Body::Interrupted
        ));
        assert!(s.chat_append(id, &user(key)).is_err());
        assert_eq!(s.chat_request(id, key)?.unwrap().seq, 1);
        assert!(s.chat_next(id, 3)?.is_none());
        Ok(())
    }
}
