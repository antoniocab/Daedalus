//! Live clients only speak IPC. Never reopen the profile's SQLite database.
use super::{Cmd, attachments};
use crate::show;
use anyhow::{Result, bail, ensure};
use legion_client::unix::Live;
use legion_protocol::{Command, Reply, chat::ChatOp as Op};
use serde_json::json;
use std::path::Path;
use uuid::Uuid;

pub(crate) fn run(mut client: Live, root: &Path, cmd: Cmd) -> Result<()> {
    if let Cmd::Watch { id, after } = cmd {
        let mut out = std::io::stdout().lock();
        client.watch_chat(id, after, |frame| legion_protocol::send(&mut out, frame))?;
        return Ok(());
    }
    let project = client.project();
    let mode: Option<legion::Mode> = if cmd.project_provider() {
        match client.call(Command::Settings {
            project,
            operation: legion_protocol::project::SettingsOp::Get,
        })? {
            Reply::Settings {
                project: p, mode, ..
            } if p == project => serde_json::from_value(serde_json::to_value(mode)?)?,
            _ => bail!("Configuración de proyecto incompatible"),
        }
    } else {
        None
    };
    let mut call = |operation| client.call(Command::Chat { project, operation });
    let op = match cmd {
        Cmd::Watch { .. } => unreachable!(),
        Cmd::New { title } => Op::Create { title, from: None },
        Cmd::Fork { id, title } => Op::Create {
            title,
            from: Some(id),
        },
        Cmd::List { archived } => {
            let mut after = None;
            let mut rows = vec![];
            loop {
                match call(Op::Next { after, archived })? {
                    Reply::End => return show(&rows),
                    Reply::Thread {
                        project: p,
                        thread,
                        title,
                    } if p == project && after.is_none_or(|a| thread > a) => {
                        rows.push((thread, title));
                        after = Some(thread);
                    }
                    _ => bail!("Página de hilos inválida"),
                }
            }
        }
        Cmd::Resume { id, after, limit } => {
            let Reply::ThreadInfo {
                project: p,
                thread,
                title,
                draft_revision,
                text,
                attachments,
                last_seq,
                archived,
                ..
            } = call(Op::Info { thread: id })?
            else {
                bail!("Hilo ausente")
            };
            ensure!(
                p == project && thread == id && (0..=last_seq).contains(&after),
                "Hilo o cursor inválido"
            );
            let mut events = vec![];
            for cursor in after..last_seq.min(after.saturating_add(limit)) {
                match call(Op::Event {
                    thread: id,
                    after: cursor,
                })? {
                    Reply::ChatEvent {
                        project: p,
                        thread,
                        seq,
                        body,
                        created,
                    } if p == project && thread == id && seq == cursor as u64 + 1 => {
                        events.push(json!({"seq":seq,"body":body,"created":created}));
                    }
                    _ => bail!("Secuencia de chat inválida"),
                }
            }
            return show(
                &json!({"id":id,"title":title,"draft_revision":draft_revision,"draft":{"text":text,"attachments":attachments},"last_seq":last_seq,"archived":archived,"events":events}),
            );
        }
        Cmd::Archive { id, undo } => Op::Archive {
            thread: id,
            archived: !undo,
        },
        Cmd::Compact { id, summary } => Op::Compact {
            thread: id,
            summary,
        },
        Cmd::Clear { id } => Op::Clear { thread: id },
        Cmd::Draft {
            id,
            text,
            attach,
            revision,
        } => {
            attachments(root, &attach, false)?;
            let reply = call(Op::Draft {
                revision: Some(revision.unwrap_or_default()),
                thread: id,
                text,
                attachments: attach,
            })?;
            return match reply {
                Reply::DraftSaved {
                    project: p,
                    thread,
                    revision,
                } if p == project && thread == id => show(&revision),
                _ => bail!("Respuesta de borrador inválida"),
            };
        }
        Cmd::Send(job) => {
            let key = job.key.unwrap_or_else(Uuid::new_v4);
            let id = job.id;
            let op = if let Some(target) = job.target(mode.as_ref())? {
                let names = if job.text.is_none() && job.share_files {
                    match call(Op::Info { thread: id })? {
                        Reply::ThreadInfo {
                            project: p,
                            thread,
                            attachments,
                            ..
                        } if p == project && thread == id => attachments,
                        _ => bail!("Borrador incompatible"),
                    }
                } else {
                    job.attach.clone()
                };
                let files = attachments(&root.canonicalize()?, &names, job.share_files)?;
                ensure!(
                    !job.share_files || !files.is_empty(),
                    "No hay adjuntos seleccionados"
                );
                let context = (!files.is_empty() || !job.attach.is_empty()).then_some(
                    legion_protocol::chat::TurnContext {
                        selected: vec![],
                        recall: None,
                        attachments: job.attach,
                        files,
                        confirmation: job.confirm_context,
                    },
                );
                Op::SendProvider {
                    draft_revision: None,
                    context,
                    preview: job.preview,
                    thread: id,
                    key,
                    target,
                    text: job.text,
                    history: job.history,
                }
            } else {
                ensure!(!job.history, "Cabra no usa historial");
                Op::SendLocal {
                    draft_revision: None,
                    thread: id,
                    key,
                    text: job.text,
                }
            };
            return match call(op)? {
                Reply::ChatPreview {
                    project: p,
                    thread,
                    provider,
                    prompt,
                    confirmation,
                } if job.preview && p == project && thread == id => {
                    show(&json!({"provider":provider,"prompt":prompt,"confirmation":confirmation}))
                }
                Reply::ChatAccepted {
                    project: p,
                    thread,
                    key: k,
                    seq,
                    duplicate,
                } if p == project && thread == id && key == k => {
                    show(&json!({"thread":id,"key":key,"seq":seq,"duplicate":duplicate}))
                }
                _ => bail!("Acuse de chat inválido"),
            };
        }
        Cmd::Stop { id, key } => Op::Cancel {
            thread: id,
            key: key.ok_or_else(|| anyhow::anyhow!("Indica --key con la petición activa"))?,
        },
        Cmd::Delete { .. } => bail!(
            "El borrado definitivo requiere el perfil en frío. Usa thread archive para ocultar el hilo."
        ),
    };
    match call(op)? {
        Reply::Thread {
            project: p, thread, ..
        } if p == project => show(&thread),
        Reply::Saved { project: p } if p == project => Ok(()),
        _ => bail!("Respuesta de chat inválida"),
    }
}
