//! Persistent local threads are separate from the provider's interactive CLI.
#[cfg(unix)]
pub(crate) mod live;
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Subcommand, ValueEnum};
use legion::{
    Store,
    chat::{Body, Cause, Draft, Source},
};
use legion_runtime::chat as provider;
use serde_json::json;
use std::{
    io::{Read, Write},
    path::Path,
};
use uuid::Uuid;

#[derive(Subcommand)]
pub enum Cmd {
    New {
        title: String,
    },
    List {
        #[arg(long)]
        archived: bool,
    },
    Archive {
        id: Uuid,
        #[arg(long)]
        undo: bool,
    },
    Draft {
        id: Uuid,
        /// Revisión de thread resume. Omitir solo para el primer guardado.
        #[arg(long)]
        revision: Option<Uuid>,
        text: String,
        #[arg(long)]
        attach: Vec<String>,
    },
    /// Sigue eventos JSON del host desde la última secuencia guardada
    #[cfg(unix)]
    Watch {
        id: Uuid,
        #[arg(long, default_value_t = 0)]
        after: u64,
    },
    /// Muestra los eventos posteriores a una secuencia del hilo
    Resume {
        id: Uuid,
        #[arg(long, default_value_t = 0)]
        after: i64,
        #[arg(long,default_value_t=100,value_parser=clap::value_parser!(i64).range(1..=1000))]
        limit: i64,
    },
    Fork {
        id: Uuid,
        title: String,
    },
    Compact {
        id: Uuid,
        summary: String,
    },
    Clear {
        id: Uuid,
    },
    Stop {
        id: Uuid,
        #[arg(long)]
        key: Option<Uuid>,
    },
    Delete {
        id: Uuid,
        #[arg(long, required = true)]
        confirm: bool,
    },
    /// Cabra funciona en local. Elegir un proveedor externo puede consumir cuota
    Send(Send),
}
#[derive(Clone, Copy, ValueEnum)]
enum Provider {
    /// Usa el agente directo o el coordinador del proyecto para este turno externo.
    Project,
    Cabra,
    Claude,
    Opencode,
    Codex,
    Api,
}
#[derive(Args)]
pub struct Send {
    id: Uuid,
    /// Omite el texto para usar el borrador guardado
    text: Option<String>,
    #[arg(long)]
    key: Option<Uuid>,
    #[arg(long, value_enum, default_value = "cabra")]
    provider: Provider,
    #[arg(long)]
    model: Option<String>,
    #[arg(long,value_parser=["low","medium","high"])]
    effort: Option<String>,
    #[arg(long)]
    attach: Vec<String>,
    /// Comparte el contenido completo. Revisa antes con --preview y elimina los secretos.
    #[arg(long)]
    share_files: bool,
    /// Huella de --share-files --preview para este turno con host
    #[arg(long, requires = "share_files", conflicts_with = "preview")]
    confirm_context: Option<String>,
    /// Incluye intercambios completados desde el último borrado o resumen
    #[arg(long)]
    history: bool,
    /// Solo en frío. Incluye fuentes del grafo para el proveedor externo
    #[arg(long)]
    recall: Option<String>,
    /// Muestra el contexto sin guardar ni invocar al proveedor. Cabra no procesa adjuntos ni fuentes
    #[arg(long)]
    preview: bool,
}
impl Send {
    fn target(&self, mode: Option<&legion::Mode>) -> Result<Option<legion_protocol::chat::Target>> {
        use legion_protocol::chat::{Provider as External, Target};
        let mut model = self.model.clone();
        let provider = match self.provider {
            Provider::Project => {
                let mode = mode.context("Configura el proyecto con mode direct o mode team")?;
                let id = legion_runtime::routing::chat_id(mode)?;
                if let legion::Mode::Direct {
                    native: Some(roles),
                    ..
                } = mode
                {
                    model.get_or_insert_with(|| roles.model.clone());
                }
                serde_json::from_value(serde_json::Value::String(id))?
            }
            Provider::Cabra => {
                use legion_protocol::providers::{BUILTIN, Role};
                BUILTIN
                    .require("cabra", Role::Chat)?
                    .check_chat(self.effort.as_deref())?;
                ensure!(
                    self.model.is_none() && self.effort.is_none(),
                    "Cabra no usa modelo ni esfuerzo"
                );
                return Ok(None);
            }
            Provider::Api => External::Api,
            Provider::Claude => External::Claude,
            Provider::Opencode => External::Opencode,
            Provider::Codex => External::Codex,
        };
        let target = Target {
            provider,
            model: model.context("Indica --model")?,
            effort: self.effort.clone(),
        };
        target.label()?;
        Ok(Some(target))
    }
}
#[cfg(unix)]
impl Cmd {
    pub(crate) fn project_provider(&self) -> bool {
        matches!(
            self,
            Self::Send(Send {
                provider: Provider::Project,
                ..
            })
        )
    }
    pub(crate) fn external(&self) -> Result<bool> {
        if let Self::Send(job) = self {
            ensure!(job.recall.is_none(), "El grafo requiere el modo en frío");
            let external = self.project_provider() || job.target(None)?.is_some();
            ensure!(
                external || (!job.preview && job.attach.is_empty() && !job.share_files),
                "Selecciona un proveedor externo para la vista previa o los adjuntos en vivo"
            );
            ensure!(
                job.text.is_some() || job.attach.is_empty(),
                "El borrador ya incluye sus adjuntos"
            );
            ensure!(
                !job.share_files || job.preview || job.confirm_context.is_some(),
                "Revisa --share-files --preview y pasa la huella con --confirm-context"
            );
            return Ok(external && !job.preview);
        }
        Ok(false)
    }
}
#[cfg(unix)]
fn attachment_file(root: &Path, name: &str) -> Result<std::fs::File> {
    use rustix::fs::{Mode, OFlags, open, openat};
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let mut dir = open(root, flags | OFlags::DIRECTORY, Mode::empty())?;
    let mut parts = name.split('/');
    let leaf = parts.next_back().context("Ruta de adjunto vacía")?;
    for part in parts {
        dir = openat(&dir, part, flags | OFlags::DIRECTORY, Mode::empty())?;
    }
    let file = std::fs::File::from(openat(&dir, leaf, flags, Mode::empty())?);
    ensure!(file.metadata()?.is_file(), "Adjunto irregular");
    Ok(file)
}

#[cfg(not(unix))]
fn attachment_file(root: &Path, name: &str) -> Result<std::fs::File> {
    let path = root.join(name);
    ensure!(path.canonicalize()? == path, "Adjunto enlazado");
    legion::local::regular(&path)
}

fn attachments(
    root: &Path,
    files: &[String],
    share: bool,
) -> Result<Vec<legion_protocol::chat::Attachment>> {
    ensure!(files.len() <= 8, "Máximo 8 adjuntos");
    if share && !files.is_empty() {
        let config = files.iter().flat_map(|name| name.split('/')).any(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                ".kube"
                    | ".gnupg"
                    | ".docker"
                    | ".config"
                    | ".netrc"
                    | ".git-credentials"
                    | ".env.example"
            )
        });
        if config {
            eprintln!("Atención: una ruta de configuración puede contener credenciales.");
        }
        eprintln!(
            "Compartir archivos incluye el texto completo. Revisa --preview antes de enviar. El filtro de rutas no detecta secretos en el contenido."
        );
    }
    let mut result = vec![];
    for name in files {
        crate::backup::check_path(name)?;
        if share {
            let mut text = String::new();
            attachment_file(root, name)?
                .take(8193)
                .read_to_string(&mut text)?;
            ensure!(text.len() <= 8192, "El adjunto supera 8 KiB");
            ensure!(!text.contains('\0'), "Adjunto binario");
            result.push(legion_protocol::chat::Attachment {
                path: name.clone(),
                text,
            });
        }
    }
    Ok(result)
}
pub fn run(store: &mut Store, root: &Path, cmd: Cmd) -> Result<()> {
    match cmd {
        #[cfg(unix)]
        Cmd::Watch { .. } => {
            bail!("thread watch requiere un host activo. Para el historial local usa thread resume")
        }
        Cmd::New { title } => super::show(&store.new_thread(title, None)?),
        Cmd::List { archived } => {
            let mut rows = vec![];
            let mut after = None;
            while let Some((id, title)) = store.thread_next(after, archived)? {
                rows.push((id, title));
                after = Some(id);
            }
            super::show(&rows)
        }
        Cmd::Archive { id, undo } => {
            let _guard = store.writer(id)?.context("Respuesta en curso")?;
            let (_, _, _, archived) = store.thread_info(id)?.context("Hilo ausente")?;
            if archived == undo {
                store.chat_append(id, &if undo { Body::Unarchive } else { Body::Archive })?;
            }
            Ok(())
        }
        Cmd::Fork { id, title } => super::show(&store.new_thread(title, Some(id))?),
        Cmd::Draft {
            id,
            text,
            attach,
            revision,
        } => {
            attachments(root, &attach, false)?;
            store
                .draft(
                    id,
                    &Draft {
                        text,
                        attachments: attach,
                    },
                    revision.unwrap_or_default(),
                )?
                .context("draft_conflict")
                .and_then(|next| super::show(&next))
        }
        Cmd::Resume { id, after, limit } => {
            ensure!(after >= 0, "Cursor inválido");
            let _guard = store.writer(id)?;
            let (title, draft, last_seq, archived) =
                store.thread_info(id)?.context("Hilo ausente")?;
            ensure!(after <= last_seq, "Cursor inválido");
            let mut events = vec![];
            for cursor in after..last_seq.min(after.saturating_add(limit)) {
                events.push(store.chat_next(id, cursor)?.context("Evento ausente")?);
            }
            super::show(
                &json!({ "id":id,"title":title,"draft":draft.content,"draft_revision":draft.revision,"last_seq":last_seq,"archived":archived,"events":events }),
            )
        }
        Cmd::Stop { id, key } => {
            if let Some(key) = key {
                ensure!(store.active_request(id)? == Some(key), "Petición inactiva");
            }
            store.chat_append(id, &Body::Cancelled)
        }
        Cmd::Send(job) => send(store, root, job),
        Cmd::Compact { id, .. } | Cmd::Clear { id } | Cmd::Delete { id, .. } => {
            let _guard = store.writer(id)?.context("Respuesta en curso")?;
            match cmd {
                Cmd::Compact { summary, .. } => {
                    ensure!(
                        !summary.trim().is_empty() && summary.len() <= 4096,
                        "Resumen vacío o demasiado largo"
                    );
                    store.chat_append(id, &Body::Compact { summary })
                }
                Cmd::Clear { .. } => store.chat_append(id, &Body::Clear),
                Cmd::Delete { confirm: true, .. } => store.delete_thread(id),
                _ => bail!("Confirma con --confirm"),
            }
        }
    }
}
fn send(store: &mut Store, root: &Path, job: Send) -> Result<()> {
    ensure!(
        job.confirm_context.is_none(),
        "La confirmación requiere un host activo"
    );
    let mode = if matches!(job.provider, Provider::Project) {
        store.mode()?
    } else {
        None
    };
    let target = job.target(mode.as_ref())?;
    let id = job.id;
    let _guard = store.writer(id)?.context("Ya hay una respuesta en curso")?;
    let (_, draft, _, archived) = store
        .thread_info(id)?
        .context("Hilo ausente en este proyecto")?;
    ensure!(!archived, "Reactiva el hilo antes de enviar");
    let request = job.key.unwrap_or_else(Uuid::new_v4);
    ensure!(!request.is_nil(), "Clave de petición inválida");
    if store.chat_request(id, request)?.is_some() {
        bail!("Petición ya registrada. Consulta thread resume {id}")
    }
    let message = if let Some(text) = job.text {
        Draft {
            text,
            attachments: job.attach,
        }
    } else {
        ensure!(job.attach.is_empty(), "El borrador ya incluye sus adjuntos");
        draft.content
    };
    ensure!(
        !message.text.trim().is_empty() && message.text.len() <= 8192,
        "Mensaje vacío o mayor de 8 KiB"
    );
    let files = attachments(root, &message.attachments, job.share_files)?;
    let history = if job.history {
        store.chat_history(id)?
    } else {
        vec![]
    };
    let mut sources = vec![];
    if let Some(q) = &job.recall {
        for f in store.recall(q, 1, 8, 2048)? {
            sources.push(Source {
                source: f.source,
                relation: f.relation,
                target: f.target,
                state: f.state,
                created: f.created,
            });
        }
    }
    let prompt = provider::prompt(&message.text, &history, &files, &sources)?;
    if job.preview {
        println!("{prompt}");
        return Ok(());
    }
    let provider = match &target {
        Some(t) => {
            legion_runtime::adapters::check_chat(t)?;
            t.label()?
        }
        None => "cabra".into(),
    };
    let revision = crate::backup::repo::head(root)?;
    store.chat_append(
        id,
        &Body::User {
            request,
            provider,
            message: message.clone(),
            history: job.history,
            revision,
            shared_files: target.is_some() && !files.is_empty(),
            context_digest: None,
        },
    )?;
    eprintln!("Petición {request}");
    let result = (|| -> Result<()> {
        if let Some(query) = job.recall {
            store.chat_append(
                id,
                &Body::Recall {
                    query,
                    sources: sources.clone(),
                },
            )?;
        }
        let mut bytes = 0;
        let mut emit = |delta: &str| -> Result<()> {
            if delta.is_empty() {
                ensure!(store.responding(id)?, "Turno detenido");
                return Ok(());
            }
            bytes += delta.len();
            ensure!(bytes <= 262144, Cause::Length);
            for part in delta.chars().collect::<Vec<_>>().chunks(1024) {
                let text: String = part.iter().collect();
                store.chat_append(id, &Body::Delta { text: text.clone() })?;
                let clean: String = text
                    .chars()
                    .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
                    .collect();
                let mut out = std::io::stdout().lock();
                out.write_all(clean.as_bytes())?;
                out.flush()?;
            }
            Ok(())
        };
        match &target {
            None => {
                emit("🐐 Cabra · Ensayo local\n")?;
                emit(&message.text)?;
                for f in sources {
                    emit(&format!("\n{} · {} · {}", f.source, f.relation, f.target))?;
                }
            }
            Some(t) => provider::stream(t, &prompt, &mut emit)?,
        }
        store.chat_append(id, &Body::Completed)?;
        println!();
        Ok(())
    })();
    if let Err(err) = &result {
        let _ = store.chat_append(id, &Cause::classify(err).terminal());
    }
    result
}
