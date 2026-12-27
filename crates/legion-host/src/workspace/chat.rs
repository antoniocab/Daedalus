use super::{Workspace, failure};
use anyhow::{Result, ensure};
use legion::{Store, chat::Body};
use legion_protocol::{ErrorCode as E, Reply, chat::ChatOp};
use std::sync::Arc;
use uuid::Uuid;

fn select(store: &mut Store, project: Uuid) -> Result<()> {
    ensure!(store.select_project(project)?, E::UnknownProject);
    Ok(())
}

impl Workspace {
    pub fn chat(self: &Arc<Self>, project: Uuid, op: ChatOp) -> Reply {
        // Preserve duplicate replay even if a tool disappeared since the original call.
        let check = match &op {
            ChatOp::SendProvider { target, .. } => legion_runtime::adapters::check_chat(target),
            _ => Ok(()),
        };
        self.with_store(|store| {
            select(store, project)?;
            self.dispatch_chat(store, project, op, check)
        })
        .unwrap_or_else(failure)
    }

    fn dispatch_chat(
        self: &Arc<Self>,
        store: &mut Store,
        project: Uuid,
        op: ChatOp,
        check: Result<(), E>,
    ) -> Result<Reply> {
        use ChatOp::*;
        let (op, external, history) = match op {
            SendProvider {
                thread,
                key,
                target,
                text,
                history,
            } => (SendLocal { thread, key, text }, Some(target), history),
            other => (other, None, false),
        };
        let thread = match &op {
            Create { title, from } => {
                ensure!(
                    !title.trim().is_empty() && title.len() <= 256,
                    E::InvalidRequest
                );
                if let Some(id) = from {
                    ensure!(store.thread_info(*id)?.is_some(), E::UnknownThread);
                }
                return Ok(Reply::Thread {
                    project,
                    thread: store.new_thread(title.clone(), *from)?,
                    title: title.clone(),
                });
            }
            Next { after, archived } => {
                return Ok(match store.thread_next(*after, *archived)? {
                    Some((thread, title)) => Reply::Thread {
                        project,
                        thread,
                        title,
                    },
                    None => Reply::End,
                });
            }
            SendProvider { .. } => unreachable!(),
            Info { thread }
            | Event { thread, .. }
            | Draft { thread, .. }
            | SendLocal { thread, .. }
            | Cancel { thread, .. }
            | Archive { thread, .. }
            | Compact { thread, .. }
            | Clear { thread } => *thread,
        };
        let (title, draft, last_seq, archived) =
            store.thread_info(thread)?.ok_or(E::UnknownThread)?;
        match op {
            Info { .. } => {
                return Ok(Reply::ThreadInfo {
                    project,
                    thread,
                    title,
                    text: draft.text,
                    attachments: draft.attachments,
                    last_seq,
                    archived,
                });
            }
            Event { after, .. } => {
                ensure!((0..=last_seq).contains(&after), E::InvalidCursor);
                return Ok(match store.chat_next(thread, after)? {
                    Some(e) => Reply::ChatEvent {
                        project,
                        thread,
                        seq: e.seq as u64,
                        created: e.created,
                        body: serde_json::to_value(e.body)?,
                    },
                    None => Reply::End,
                });
            }
            Archive {
                archived: desired, ..
            } => {
                ensure!(!store.responding(thread)?, E::InvalidTransition);
                if archived != desired {
                    store.chat_append(
                        thread,
                        &if desired {
                            Body::Archive
                        } else {
                            Body::Unarchive
                        },
                    )?;
                }
            }
            _ if archived => return Ok(Reply::error(E::InvalidTransition)),
            Draft {
                text, attachments, ..
            } => {
                let d = legion::chat::Draft { text, attachments };
                ensure!(
                    d.attachments.len() <= 8 && serde_json::to_vec(&d)?.len() <= 10240,
                    E::InvalidRequest
                );
                store.draft(thread, &d)?;
            }
            SendLocal { key, text, .. } => {
                ensure!(!key.is_nil(), E::InvalidRequest);
                let label = match &external {
                    Some(t) => t.label()?,
                    None => {
                        use legion_protocol::providers::{BUILTIN, Role};
                        BUILTIN.require("cabra", Role::Chat)?;
                        "cabra".into()
                    }
                };
                if let Some(e) = store.chat_request(thread, key)? {
                    ensure!(
                        matches!(e.body,Body::User{provider,message,history:h,..} if provider==label && h==history && text.as_ref().is_none_or(|t|t==&message.text)),
                        E::TaskConflict
                    );
                    return Ok(Reply::ChatAccepted {
                        project,
                        thread,
                        key,
                        seq: e.seq,
                        duplicate: true,
                    });
                }
                ensure!(!store.responding(thread)?, E::InvalidTransition);
                let message = text
                    .map(|text| legion::chat::Draft {
                        text,
                        attachments: vec![],
                    })
                    .unwrap_or(draft);
                ensure!(
                    !message.text.trim().is_empty() && message.text.len() <= 8192,
                    E::InvalidRequest
                );
                let answer = message.text.clone();
                let input = if let Some(target) = external {
                    check?;
                    let past = if history {
                        store.chat_history(thread)?
                    } else {
                        vec![]
                    };
                    let prompt = legion_runtime::chat::prompt(&answer, &past, &[], &[])
                        .map_err(|_| E::InvalidRequest)?;
                    Some(serde_json::to_vec(&(target, prompt))?)
                } else {
                    None
                };
                let user = Body::User {
                    request: key,
                    provider: label,
                    message,
                    history,
                    shared_files: false,
                    revision: None,
                };
                ensure!(serde_json::to_vec(&user)?.len() <= 12288, E::InvalidRequest);
                let permit = self.workers.worker(project)?;
                store.chat_append(thread, &user)?;
                let host = Arc::clone(self);
                if std::thread::Builder::new()
                    .spawn(move || {
                        let _permit = permit;
                        let result = match input {
                            Some(input) => host.external_answer(project, thread, key, &input),
                            None => host.local_answer(project, thread, key, &answer),
                        };
                        if result.is_err() {
                            let _ = host.emit(project, thread, key, Body::Failed);
                        }
                    })
                    .is_err()
                {
                    store.chat_append(thread, &Body::Failed)?;
                    return Ok(Reply::error(E::ChatUnavailable));
                }
                return Ok(Reply::ChatAccepted {
                    project,
                    thread,
                    key,
                    seq: last_seq + 1,
                    duplicate: false,
                });
            }
            Cancel { key, .. } => {
                ensure!(store.active_request(thread)? == Some(key), E::NotActive);
                store.chat_append(thread, &Body::Cancelled)?;
                self.chat_changed.notify_all();
            }
            Compact { summary, .. } => {
                ensure!(
                    !summary.trim().is_empty()
                        && summary.len() <= 4096
                        && serde_json::to_vec(&summary)?.len() <= 12000,
                    E::InvalidRequest
                );
                ensure!(!store.responding(thread)?, E::InvalidTransition);
                store.chat_append(thread, &Body::Compact { summary })?;
            }
            Clear { .. } => {
                ensure!(!store.responding(thread)?, E::InvalidTransition);
                store.chat_append(thread, &Body::Clear)?;
            }
            SendProvider { .. } | Create { .. } | Next { .. } => unreachable!(),
        }
        Ok(Reply::Saved { project })
    }

    /// A disconnected reader owns no work. The event log is the only replay buffer.
    pub fn follow_chat(
        &self,
        project: Uuid,
        thread: Uuid,
        mut after: u64,
        reply: &mut impl FnMut(Reply) -> Result<()>,
    ) -> Result<()> {
        loop {
            let frame = self
                .next_frame(project, thread, after)
                .unwrap_or_else(failure);
            match &frame {
                Reply::ChatEvent { seq, .. } => after = *seq,
                Reply::ChatPending { .. } => {}
                _ => return reply(frame),
            }
            // next_frame dropped the catalog guard before any potentially blocking I/O.
            reply(frame)?;
        }
    }

    fn next_frame(&self, project: Uuid, thread: Uuid, after: u64) -> Result<Reply> {
        use std::time::{Duration, Instant};
        let cursor = i64::try_from(after).map_err(|_| E::InvalidCursor)?;
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut guard = self.catalog()?;
        loop {
            let store = guard.as_mut().ok_or(E::StorageError)?;
            // Another client can select a different project while we wait.
            select(store, project)?;
            if let Some(entry) = store.chat_next(thread, cursor)? {
                return Ok(Reply::ChatEvent {
                    project,
                    thread,
                    seq: entry.seq as u64,
                    created: entry.created,
                    body: serde_json::to_value(entry.body)?,
                });
            }
            let (_, _, last, _) = store.thread_info(thread)?.ok_or(E::UnknownThread)?;
            ensure!(last == cursor, E::InvalidCursor);
            if !store.responding(thread)? {
                return Ok(Reply::End);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(Reply::ChatPending {
                    project,
                    thread,
                    after,
                });
            }
            // Wait atomically with the same mutex used for appends. Re-check on every wake.
            guard = self
                .chat_changed
                .wait_timeout(guard, remaining)
                .map_err(|_| E::StorageError)?
                .0;
        }
    }

    // Every chunk checks ownership again. A late worker cannot append to the next turn.
    fn emit(&self, project: Uuid, thread: Uuid, key: Uuid, body: Body) -> Result<()> {
        self.with_store(|store| {
            select(store, project)?;
            ensure!(store.active_request(thread)? == Some(key), E::NotActive);
            store.chat_append(thread, &body)?;
            self.chat_changed.notify_all();
            Ok(())
        })
    }

    fn external_answer(&self, project: Uuid, thread: Uuid, key: Uuid, input: &[u8]) -> Result<()> {
        let cancelled = || {
            self.with_store(|store| {
                select(store, project)?;
                Ok(store.active_request(thread)? != Some(key))
            })
            .unwrap_or(true)
        };
        super::worker::chat(input, cancelled, |text| {
            self.emit(
                project,
                thread,
                key,
                Body::Delta {
                    text: text.to_owned(),
                },
            )
        })?;
        self.emit(project, thread, key, Body::Completed)
    }

    fn local_answer(&self, project: Uuid, thread: Uuid, key: Uuid, text: &str) -> Result<()> {
        self.emit(
            project,
            thread,
            key,
            Body::Delta {
                text: "🐐 Cabra · Ensayo local\n".into(),
            },
        )?;
        let size = if self.cabra_delay.is_zero() {
            1024
        } else {
            128
        };
        for chunk in text.chars().collect::<Vec<_>>().chunks(size) {
            if !self.cabra_delay.is_zero() {
                std::thread::sleep(self.cabra_delay);
            }
            self.emit(
                project,
                thread,
                key,
                Body::Delta {
                    text: chunk.iter().collect(),
                },
            )?;
        }
        self.emit(project, thread, key, Body::Completed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Result<(tempfile::TempDir, Arc<Workspace>, Uuid, Uuid)> {
        let dir = tempfile::tempdir()?;
        let host = Arc::new(Workspace::new(
            dir.path().join("db"),
            std::time::Duration::ZERO,
        ));
        let (p, t) = host.with_store(|s| {
            let p = s.register_project(dir.path())?;
            select(s, p)?;
            Ok((p, s.new_thread("test".into(), None)?))
        })?;
        Ok((dir, host, p, t))
    }
    fn begin(host: &Workspace, t: Uuid, request: Uuid) -> Result<()> {
        host.with_store(|s| {
            s.chat_append(
                t,
                &Body::User {
                    request,
                    provider: "cabra".into(),
                    message: legion::chat::Draft {
                        text: "a".into(),
                        attachments: vec![],
                    },
                    history: false,
                    shared_files: false,
                    revision: None,
                },
            )
        })
    }

    #[test]
    fn heartbeat_preserves_cursor_and_does_not_hold_the_store_during_delivery() -> Result<()> {
        let (_dir, host, p, t) = setup()?;
        let begin = |key| begin(&host, t, key);
        let key = Uuid::new_v4();
        begin(key)?;
        let mut frames = vec![];
        host.follow_chat(p, t, 1, &mut |frame| {
            // A sink must be able to access the store even when the network is stalled.
            assert!(host.store.try_lock().is_ok());
            if matches!(frame, Reply::ChatPending { after: 1, .. }) {
                assert!(matches!(
                    host.chat(p, ChatOp::Cancel { thread: t, key }),
                    Reply::Saved { .. }
                ));
            }
            frames.push(frame);
            Ok(())
        })?;
        assert!(matches!(
            frames.as_slice(),
            [
                Reply::ChatPending { after: 1, .. },
                Reply::ChatEvent { seq: 2, .. },
                Reply::End
            ]
        ));
        assert_eq!(host.with_store(|s| s.session(t))?.events.len(), 2);
        Ok(())
    }
    #[test]
    fn stale_cancel_and_late_deltas_cannot_touch_a_new_turn() -> Result<()> {
        let (_dir, host, p, t) = setup()?;
        let begin = |key| begin(&host, t, key);
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        begin(a)?;
        assert!(matches!(
            host.chat(p, ChatOp::Cancel { thread: t, key: a }),
            Reply::Saved { .. }
        ));
        begin(b)?;
        assert!(matches!(
            host.chat(p, ChatOp::Cancel { thread: t, key: a }),
            Reply::Error { code: E::NotActive }
        ));
        assert!(
            host.emit(
                p,
                t,
                a,
                Body::Delta {
                    text: "late".into()
                }
            )
            .is_err()
        );
        host.emit(p, t, b, Body::Delta { text: "ok".into() })?;
        host.emit(p, t, b, Body::Completed)?;
        assert_eq!(host.with_store(|s| s.session(t))?.context()[1].1, "ok");
        Ok(())
    }
}
