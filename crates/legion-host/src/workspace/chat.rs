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
        self.with_store(|store| {
            select(store, project)?;
            self.dispatch_chat(store, project, op)
        })
        .unwrap_or_else(failure)
    }

    fn dispatch_chat(
        self: &Arc<Self>,
        store: &mut Store,
        project: Uuid,
        op: ChatOp,
    ) -> Result<Reply> {
        use ChatOp::*;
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
                if let Some(e) = store.chat_request(thread, key)? {
                    ensure!(
                        matches!(e.body,Body::User{provider,message,..} if provider=="cabra" && text.as_ref().is_none_or(|t|t==&message.text)),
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
                let user = Body::User {
                    request: key,
                    provider: "cabra".into(),
                    message,
                    history: false,
                    shared_files: false,
                    revision: None,
                };
                ensure!(serde_json::to_vec(&user)?.len() <= 12288, E::InvalidRequest);
                store.chat_append(thread, &user)?;
                let host = Arc::clone(self);
                if std::thread::Builder::new()
                    .spawn(move || {
                        if host.local_answer(project, thread, key, &answer).is_err() {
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
            Create { .. } | Next { .. } => unreachable!(),
        }
        Ok(Reply::Saved { project })
    }

    // Every chunk checks ownership again. A late worker cannot append to the next turn.
    fn emit(&self, project: Uuid, thread: Uuid, key: Uuid, body: Body) -> Result<()> {
        self.with_store(|store| {
            select(store, project)?;
            ensure!(store.active_request(thread)? == Some(key), E::NotActive);
            store.chat_append(thread, &body)
        })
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
        for chunk in text.chars().collect::<Vec<_>>().chunks(1024) {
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
    #[test]
    fn stale_cancel_and_late_deltas_cannot_touch_a_new_turn() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let host = Arc::new(Workspace::new(dir.path().join("db")));
        let (p, t) = host.with_store(|s| {
            let p = s.register_project(dir.path())?;
            select(s, p)?;
            Ok((p, s.new_thread("test".into(), None)?))
        })?;
        let begin = |request| {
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
        };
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
