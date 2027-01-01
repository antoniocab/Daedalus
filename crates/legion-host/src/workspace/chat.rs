use super::{Workspace, failure};
use anyhow::{Result, ensure};
use legion::{Store, chat::Body};
use legion_protocol::{ErrorCode as E, Reply, chat::ChatOp};
use std::sync::Arc;
use uuid::Uuid;

fn digest(value: &impl serde::Serialize) -> Result<String> {
    use sha2::{Digest, Sha256};
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(value)?)))
}

fn validate_paths(paths: &[String]) -> Result<()> {
    ensure!(paths.len() <= 8, E::InvalidRequest);
    for (i, path) in paths.iter().enumerate() {
        ensure!(
            !paths[..i].contains(path) && legion::local::check_path(path).is_ok(),
            E::InvalidRequest
        );
    }
    Ok(())
}

fn select(store: &mut Store, project: Uuid) -> Result<()> {
    ensure!(store.select_project(project)?, E::UnknownProject);
    Ok(())
}

pub(super) type ChatWorkers = Arc<std::sync::Mutex<std::collections::HashSet<(Uuid, Uuid, Uuid)>>>;
struct Running(ChatWorkers, (Uuid, Uuid, Uuid));
impl Drop for Running {
    fn drop(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.1);
    }
}
impl Workspace {
    // Re-read the authoritative turn. Never trust a WebView-supplied answer.
    pub(crate) fn proposed_clock(&self, project: Uuid, thread: Uuid, key: Uuid) -> Result<bool> {
        self.with_store(|store| {
            select(store, project)?;
            let Some((_, _, last, false)) = store.thread_info(thread)? else {return Ok(false)};
            let Some(entry) = store.chat_request(thread,key)? else {return Ok(false)};
            if !matches!(entry.body, Body::User{message,provider, ..} if message.text.starts_with("/computer ") && provider!="cabra") {
                return Ok(false);
            }
            let mut answer = String::new();
            let mut seq = entry.seq;
            for _ in 0..64 {
                let Some(event) = store.chat_next(thread,seq)? else {break};
                seq = event.seq;
                match event.body {
                    Body::Delta{text} if answer.len()+text.len()<=128 => answer.push_str(&text),
                    Body::Completed => return Ok(seq==last && answer.trim()==legion_protocol::desktop::CLOCK_PROPOSAL),
                    _ => break,
                }
            }
            Ok(false)
        })
    }

    pub(super) fn chat_busy(&self, project: Uuid, thread: Uuid) -> Result<bool> {
        Ok(self
            .chat_workers
            .lock()
            .map_err(|_| E::StorageError)?
            .iter()
            .any(|&(p, t, _)| p == project && t == thread))
    }
    pub fn chat(self: &Arc<Self>, project: Uuid, mut op: ChatOp) -> Reply {
        // Resolve before both the disclosure preview and the actual dispatch.
        if let ChatOp::SendProvider { target, text, .. } = &mut op
            && target.effort.as_deref() == Some("auto")
        {
            match legion_runtime::effort::selected(
                "auto",
                text.as_deref().unwrap_or_default(),
                target.provider.adapter_id(),
            ) {
                Ok(Some(level)) => target.effort = Some(level.name().into()),
                _ => return Reply::error(E::InvalidRequest),
            }
        }
        // Preserve duplicate replay even if a tool disappeared since the original call.
        let check = match &op {
            ChatOp::SendProvider {
                target,
                preview: false,
                ..
            } => legion_runtime::adapters::check_chat(target),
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
        let (op, external, history, preview, context) = match op {
            SendProvider {
                draft_revision,
                thread,
                key,
                target,
                text,
                history,
                preview,
                context,
            } => (
                SendLocal {
                    thread,
                    key,
                    text,
                    draft_revision,
                },
                Some(target),
                history,
                preview,
                context.unwrap_or_default(),
            ),
            other => (other, None, false, false, Default::default()),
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
                    replay_after: store.chat_replay_after(thread, last_seq)?,
                    active_request: store.active_request(thread)?,
                    cycle_goal: store.thread_cycle(thread)?,
                    project,
                    thread,
                    title,
                    draft_revision: draft.revision,
                    text: draft.content.text,
                    attachments: draft.content.attachments,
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
                if desired {
                    ensure!(
                        !self.chat_busy(project, thread)? && !store.thread_has_live_goal(thread)?,
                        E::InvalidTransition
                    );
                }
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
                text,
                attachments,
                revision,
                ..
            } => {
                validate_paths(&attachments)?;
                let d = legion::chat::Draft { text, attachments };
                ensure!(serde_json::to_vec(&d)?.len() <= 10240, E::InvalidRequest);
                let next = store
                    .draft(thread, &d, revision.unwrap_or_default())?
                    .ok_or(E::DraftConflict)?;
                if revision.is_some() {
                    return Ok(Reply::DraftSaved {
                        project,
                        thread,
                        revision: next,
                    });
                }
            }
            SendLocal {
                key,
                text,
                draft_revision,
                ..
            } => {
                ensure!(!key.is_nil(), E::InvalidRequest);
                let label = match &external {
                    Some(t) => t.label()?,
                    None => {
                        use legion_protocol::providers::{BUILTIN, Role};
                        BUILTIN.require("cabra", Role::Chat)?;
                        "cabra".into()
                    }
                };
                // Check the effective text, including sends from a saved draft, before preview or dispatch.
                if external.is_some()
                    && text
                        .as_deref()
                        .unwrap_or(&draft.content.text)
                        .starts_with("/computer ")
                {
                    ensure!(
                        !history
                            && context.selected.is_empty()
                            && context.files.is_empty()
                            && context.recall.is_none()
                            && context.attachments.is_empty()
                            && context.confirmation.is_none()
                            && (text.is_some() || draft.content.attachments.is_empty()),
                        E::InvalidRequest
                    );
                }
                let shared = !context.files.is_empty();
                let selective = !context.selected.is_empty();
                ensure!(
                    !selective
                        || (!history
                            && (shared || context.attachments.is_empty())
                            && text.is_some()
                            && context.selected.len() <= 20),
                    E::InvalidRequest
                );
                ensure!(
                    text.is_some() || context.attachments.is_empty(),
                    E::InvalidRequest
                );
                let disclosure = shared || selective || context.recall.is_some();
                ensure!(
                    context.recall.is_none() || (text.is_some() && !history),
                    E::InvalidRequest
                );
                ensure!(
                    context.confirmation.is_some() == (disclosure && !preview),
                    E::InvalidRequest
                );
                let context_digest = (disclosure || !context.attachments.is_empty())
                    .then(|| digest(&(&context, &text)))
                    .transpose()?;
                if !preview && let Some(e) = store.chat_request(thread, key)? {
                    ensure!(
                        matches!(e.body, Body::User{provider,message,history:h, context_digest: saved, shared_files, ..}
                            if provider==label && h==history && saved == context_digest && shared_files == shared
                            && text.as_ref().is_none_or(|t|t==&message.text)),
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
                ensure!(
                    draft_revision.is_none_or(|rev| rev == draft.revision),
                    E::DraftConflict
                );
                let message = text
                    .map(|text| legion::chat::Draft {
                        text,
                        attachments: context.attachments,
                    })
                    .unwrap_or(draft.content);
                ensure!(
                    !message.text.trim().is_empty() && message.text.len() <= 8192,
                    E::InvalidRequest
                );
                validate_paths(&message.attachments)?;
                ensure!(
                    serde_json::to_vec(&message)?.len() <= 10240,
                    E::InvalidRequest
                );
                if shared {
                    ensure!(
                        context
                            .files
                            .iter()
                            .map(|f| &f.path)
                            .eq(message.attachments.iter())
                            && context
                                .files
                                .iter()
                                .all(|f| f.text.len() <= 8192 && !f.text.contains('\0')),
                        E::InvalidRequest
                    );
                }
                let answer = message.text.clone();
                let input = if let Some(target) = external {
                    check?;
                    let past = if selective {
                        store
                            .history_window(thread, &context.selected)
                            .map_err(|_| E::InvalidRequest)?
                    } else if history {
                        store.chat_history(thread)?
                    } else {
                        vec![]
                    };
                    // Resolve again on dispatch so changed or forgotten facts invalidate the proof.
                    let mut sources = Vec::new();
                    if let Some(query) = &context.recall {
                        ensure!(
                            !query.trim().is_empty() && query.len() <= 256,
                            E::InvalidRequest
                        );
                        for f in store
                            .recall(query, 0, 5, 4096)
                            .map_err(|_| E::InvalidRequest)?
                        {
                            sources.push(legion::chat::Source {
                                source: f.source,
                                relation: f.relation,
                                target: f.target,
                                created: f.created,
                                state: f.state,
                            });
                        }
                        ensure!(!sources.is_empty(), E::InvalidRequest);
                    }
                    let prompt =
                        legion_runtime::chat::prompt(&answer, &past, &context.files, &sources)
                            .map_err(|_| E::InvalidRequest)?;
                    if preview || disclosure {
                        let confirmation = digest(&(
                            project,
                            thread,
                            last_seq,
                            &target,
                            history,
                            &message.attachments,
                            &prompt,
                        ))?;
                        if preview {
                            let reply = Reply::ChatPreview {
                                project,
                                thread,
                                provider: label,
                                prompt,
                                confirmation,
                            };
                            return Ok(reply);
                        }
                        ensure!(
                            context.confirmation.as_ref() == Some(&confirmation),
                            E::TaskConflict
                        );
                    }
                    Some(serde_json::to_vec(&(target, prompt))?)
                } else {
                    None
                };
                let user = Body::User {
                    request: key,
                    provider: label,
                    message,
                    history,
                    shared_files: shared,
                    context_digest,
                    revision: None,
                };
                ensure!(serde_json::to_vec(&user)?.len() <= 12288, E::InvalidRequest);
                let permit = self.workers.worker(project)?;
                store.chat_append_from_draft(thread, &user, draft_revision)?;
                let running = Running(self.chat_workers.clone(), (project, thread, key));
                self.chat_workers
                    .lock()
                    .map_err(|_| E::StorageError)?
                    .insert(running.1);
                let host = Arc::clone(self);
                if std::thread::Builder::new()
                    .spawn(move || {
                        let _permit = permit;
                        let _running = running;
                        let result = match input {
                            Some(input) => host.external_answer(project, thread, key, &input),
                            None => host.local_answer(project, thread, key, &answer),
                        };
                        if let Err(err) = result {
                            use legion::chat::Cause;
                            let cause = if err.is::<Cause>() || err.is::<legion::cycle::Failure>() {
                                Cause::classify(&err)
                            } else {
                                Cause::Worker
                            };
                            let _ = host.emit(project, thread, key, cause.terminal());
                        }
                    })
                    .is_err()
                {
                    store.chat_append(thread, &legion::chat::Cause::Worker.terminal())?;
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
        begin_as(host, t, request, "cabra", "a")
    }
    fn begin_as(
        host: &Workspace,
        t: Uuid,
        request: Uuid,
        provider: &str,
        text: &str,
    ) -> Result<()> {
        host.with_store(|s| {
            s.chat_append(
                t,
                &Body::User {
                    request,
                    provider: provider.into(),
                    message: legion::chat::Draft {
                        text: text.into(),
                        attachments: vec![],
                    },
                    history: false,
                    shared_files: false,
                    context_digest: None,
                    revision: None,
                },
            )
        })
    }

    #[test]
    fn only_a_complete_current_opted_in_turn_can_propose_the_clock() -> Result<()> {
        let (_dir, host, p, t) = setup()?;
        let command = "/computer comprobar Reloj";
        let marker = legion_protocol::desktop::CLOCK_PROPOSAL;
        let mut previous = None;
        for (provider, message, answer, terminal, allowed) in [
            ("opencode/test", command, marker, Body::Completed, true),
            ("opencode/test", "hola", marker, Body::Completed, false),
            ("cabra", command, marker, Body::Completed, false),
            (
                "opencode/test",
                command,
                "LEGION_OBSERVE_CLOCK extra",
                Body::Completed,
                false,
            ),
            ("opencode/test", command, marker, Body::Cancelled, false),
        ] {
            let key = Uuid::new_v4();
            begin_as(&host, t, key, provider, message)?;
            if let Some(old) = previous {
                assert!(!host.proposed_clock(p, t, old)?);
            }
            host.emit(
                p,
                t,
                key,
                Body::Delta {
                    text: answer.into(),
                },
            )?;
            assert!(!host.proposed_clock(p, t, key)?);
            host.emit(p, t, key, terminal)?;
            assert_eq!(host.proposed_clock(p, t, key)?, allowed);
            assert!(!host.proposed_clock(p, Uuid::new_v4(), key)?);
            previous = Some(key);
        }
        Ok(())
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
