use crate::{Action, GoalCmd, show};
use anyhow::{Result, bail, ensure};
use legion_client::unix::Live;
use legion_protocol::{Command, GoalAction, Reply, project::MemoryOp};
use serde_json::json;
use std::io::{self, BufRead, IsTerminal, Read};

// One bounded line, including its delimiter. Never parse a truncated prefix
// or include the submitted permission in an error.
fn parse_proof(input: &mut impl BufRead) -> Result<uuid::Uuid> {
    use legion_protocol::ErrorCode::PermissionDenied;
    const LIMIT: u64 = 64;
    let mut line = zeroize::Zeroizing::new(Vec::new());
    let bytes = input.take(LIMIT + 1).read_until(b'\n', &mut line)?;
    ensure!(bytes <= LIMIT as usize, PermissionDenied);
    let value = std::str::from_utf8(&line).map_err(|_| PermissionDenied)?;
    Ok(value.trim().parse().map_err(|_| PermissionDenied)?)
}

pub(crate) fn proof(profile: Option<&std::path::Path>, kind: &str) -> Result<uuid::Uuid> {
    ensure!(
        profile.is_some() && !io::stdin().is_terminal(),
        "Usa --host-profile y pasa el permiso de {kind} por stdin"
    );
    parse_proof(&mut io::stdin().lock())
}

fn goal_json(goal: i64, objective: &str, state: &str) -> serde_json::Value {
    json!({
        "id": goal,
        "objective": objective,
        "state": state
    })
}

fn goal_reply(
    reply: Reply,
    project: uuid::Uuid,
    expected: Option<i64>,
) -> Result<serde_json::Value> {
    match reply {
        Reply::Goal {
            project: reply_project,
            goal,
            objective,
            state,
            truncated,
            ..
        } => {
            ensure!(
                reply_project == project,
                "El proyecto de la respuesta no coincide"
            );
            if let Some(expected) = expected {
                ensure!(goal == expected, "El objetivo de la respuesta no coincide");
            }
            if truncated {
                eprintln!("Advertencia: respuesta truncada");
            }
            Ok(goal_json(goal, &objective, &state))
        }
        _ => bail!("Respuesta inesperada del servidor"),
    }
}

fn change_goal(
    client: &mut Live,
    project: uuid::Uuid,
    goal: i64,
    action: GoalAction,
) -> Result<()> {
    let reply = client.call(Command::GoalChange {
        project,
        goal,
        action,
    })?;
    show(&goal_reply(reply, project, Some(goal))?)
}

fn list_goals(client: &mut Live, project: uuid::Uuid) -> Result<Vec<serde_json::Value>> {
    let mut goals = Vec::new();
    let mut after = 0_i64;

    loop {
        match client.call(Command::GoalNext { project, after })? {
            Reply::End => break,
            Reply::Goal {
                project: reply_project,
                goal,
                objective,
                state,
                truncated,
                ..
            } => {
                ensure!(
                    reply_project == project,
                    "El proyecto de la respuesta no coincide"
                );
                ensure!(
                    goal > after,
                    "Los identificadores de objetivo no son estrictamente crecientes"
                );
                if truncated {
                    let Reply::GoalStatus {
                        view: Some(view),
                        state,
                        ..
                    } = client.goal_status(goal)?
                    else {
                        bail!("Respuesta de objetivo incompleta");
                    };
                    goals.push(goal_json(goal, &view.objective, &state));
                } else {
                    goals.push(goal_json(goal, &objective, &state));
                }
                after = goal;
            }
            _ => bail!("Respuesta inesperada del servidor"),
        }
    }

    goals.reverse();
    Ok(goals)
}

fn history(client: &mut Live, project: uuid::Uuid, goal: i64) -> Result<Vec<serde_json::Value>> {
    let mut events = Vec::new();
    let mut after = 0_i64;

    loop {
        match client.call(Command::GoalEvent {
            project,
            goal,
            after,
        })? {
            Reply::End => break,
            Reply::GoalEvent {
                project: reply_project,
                goal: reply_goal,
                seq,
                created,
                state,
                detail,
                truncated,
            } => {
                ensure!(
                    reply_project == project,
                    "El proyecto de la respuesta no coincide"
                );
                ensure!(
                    reply_goal == goal,
                    "El objetivo de la respuesta no coincide"
                );
                ensure!(
                    seq > after,
                    "La secuencia de eventos no es estrictamente creciente"
                );
                if truncated {
                    eprintln!("El evento {seq} se muestra truncado");
                }
                events.push(json!({
                    "seq": seq,
                    "created": created,
                    "state": state,
                    "detail": detail
                }));
                after = seq;
            }
            _ => bail!("Respuesta inesperada del servidor"),
        }
    }

    Ok(events)
}

pub(super) fn run(client: &mut Live, action: Action) -> Result<()> {
    let project = client.project();

    match action {
        Action::Goal(cmd) => match cmd {
            GoalCmd::Add { objective, key } => {
                let key = key.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                let reply = client.call(Command::GoalCreate {
                    thread: None,
                    project,
                    key,
                    objective,
                })?;
                show(&goal_reply(reply, project, None)?)
            }
            GoalCmd::Pause { id } => change_goal(client, project, id, GoalAction::Pause),
            GoalCmd::Resume { id } => change_goal(client, project, id, GoalAction::Resume),
            GoalCmd::Cancel { id } => change_goal(client, project, id, GoalAction::Cancel),
            GoalCmd::List => {
                let goals = list_goals(client, project)?;
                show(&goals)
            }
        },
        Action::History { id } => {
            let events = history(client, project, id)?;
            show(&events)
        }
        Action::Remember {
            source,
            relation,
            target,
        } => {
            let reply = client.call(Command::Memory {
                project,
                operation: MemoryOp::Remember {
                    source,
                    relation,
                    target,
                },
            })?;

            match reply {
                Reply::Remembered {
                    project: reply_project,
                    id,
                } => {
                    ensure!(
                        reply_project == project,
                        "El proyecto de la respuesta no coincide"
                    );
                    show(&id)
                }
                _ => bail!("Respuesta inesperada del servidor"),
            }
        }
        Action::Forget { id } => {
            let reply = client.call(Command::Memory {
                project,
                operation: MemoryOp::Forget { id },
            })?;

            match reply {
                Reply::Forgotten {
                    project: reply_project,
                    id: reply_id,
                } => {
                    ensure!(
                        reply_project == project,
                        "El proyecto de la respuesta no coincide"
                    );
                    ensure!(
                        reply_id == id,
                        "El identificador de la respuesta no coincide"
                    );
                    Ok(())
                }
                _ => bail!("Respuesta inesperada del servidor"),
            }
        }
        Action::Recall {
            query,
            hops,
            limit,
            bytes,
        } => {
            let limit = u8::try_from(limit)
                .map_err(|_| anyhow::anyhow!("El límite está fuera de rango"))?;
            let bytes = u16::try_from(bytes)
                .map_err(|_| anyhow::anyhow!("El tamaño en bytes está fuera de rango"))?;

            let reply = client.call(Command::Memory {
                project,
                operation: MemoryOp::Recall {
                    query,
                    hops,
                    limit,
                    bytes,
                },
            })?;

            match reply {
                Reply::Facts {
                    project: reply_project,
                    facts,
                } => {
                    ensure!(
                        reply_project == project,
                        "El proyecto de la respuesta no coincide"
                    );
                    let line = serde_json::to_string(&facts)?;
                    println!("{line}");
                    Ok(())
                }
                _ => bail!("Respuesta inesperada del servidor"),
            }
        }
        Action::Memory { id, origin, depth } => {
            let reply = client.call(Command::Memory {
                project,
                operation: MemoryOp::Evidence {
                    goal: id,
                    origin,
                    depth,
                },
            })?;

            match reply {
                Reply::Evidence {
                    project: reply_project,
                    edges,
                    truncated,
                } => {
                    ensure!(
                        reply_project == project,
                        "El proyecto de la respuesta no coincide"
                    );
                    if truncated {
                        eprintln!("Advertencia: la evidencia está truncada");
                    }
                    show(&edges)
                }
                _ => bail!("Respuesta inesperada del servidor"),
            }
        }
        _ => bail!("Operación no disponible"),
    }
}

pub(super) fn dispatch(
    db: &std::path::Path,
    profile: Option<&std::path::Path>,
    root: &std::path::Path,
    action: Action,
) -> Result<()> {
    use crate::settings;
    use legion_protocol::capabilities::{Capabilities, EngineCapability as Cap};
    let mut requested = Capabilities::default();
    requested.engine.insert(Cap::Workspace);
    if let Action::Usage { refresh } = action {
        use legion_protocol::usage::Source;
        let refresh = match refresh.as_deref() {
            Some("codex") => Some(Source::Codex),
            Some("opencode") => Some(Source::Opencode),
            Some("claude") => Some(Source::Claude),
            None => None,
            _ => bail!("Proveedor no disponible"),
        };
        let (cap, flag) = if refresh.is_some() {
            (Cap::RefreshUsage, "--issue-usage-refresh")
        } else {
            (Cap::Usage, "--issue-usage")
        };
        let proof = proof(profile, flag)?;
        requested.engine.insert(cap);
        let mut client = Live::open_with_proof(db, profile, root, requested, Some(proof))?;
        let project = client.project();
        return match client.call(Command::Usage { project, refresh })? {
            Reply::Usage { project: p, report } if p == project => show(&report),
            _ => bail!("Respuesta inesperada del servidor"),
        };
    }
    if let Action::Instances(cmd) = action {
        let operation = cmd.operation()?;
        let proof = proof(profile, "--issue-instances")?;
        requested.engine.insert(Cap::Instances);
        let mut client = Live::open_with_proof(db, profile, root, requested, Some(proof))?;
        let project = client.project();
        let reply = client.call(Command::Instances { project, operation })?;
        return match &reply {
            Reply::Instances {
                project: p,
                entries,
            } if *p == project => show(entries),
            Reply::InstancesCommitted {
                project: p,
                refresh_error,
            } if *p == project => {
                eprintln!(
                    "Cambio confirmado. Falló la actualización ({refresh_error}). Consulta la lista sin repetir el cambio."
                );
                show(&reply)
            }
            _ => bail!("Respuesta inesperada del servidor"),
        };
    }
    if let Action::Desktop(cmd) = action {
        let proof = proof(profile, "escritorio")?;
        requested.desktop.insert(cmd.capability());
        let client = Live::open_with_proof(db, profile, root, requested, Some(proof))?;
        return crate::desktop::run(client, root, cmd);
    }
    if let Action::Terminal { shell } = action {
        let proof = proof(profile, "--issue-terminal")?;
        requested.engine.insert(Cap::Terminal);
        let client = Live::open_with_proof(db, profile, root, requested, Some(proof))?;
        return crate::terminal::run(client, shell);
    }
    if let Action::Git(cmd) = action {
        let proof = proof(profile, "Git")?;
        requested.engine.insert(Cap::Git);
        let mutation = cmd.mutation();
        if let Some((change, Some(_))) = &mutation {
            change.kind().request(&mut requested);
        }
        let mut client = Live::open_with_proof(db, profile, root, requested, Some(proof))?;
        if let Some((change, confirm)) = mutation {
            let project = client.project();
            let reply = client.call(Command::GitChange {
                project,
                change,
                confirm,
            })?;
            return match &reply {
                Reply::GitReview { project: p, .. } | Reply::GitChanged { project: p, .. }
                    if *p == project =>
                {
                    show(&reply)
                }
                _ => bail!("Respuesta Git incompatible"),
            };
        }
        return git(client, cmd);
    }
    if let Action::Files(cmd) = action {
        use legion_protocol::files::FileOp;
        let proof = proof(profile, "archivos")?;
        requested.engine.insert(Cap::Files);
        let operation = match cmd {
            Files::List { path, after } => FileOp::List { path, after },
            Files::Read { path } => FileOp::Read { path },
            Files::Save { path, revision } => {
                requested.engine.insert(Cap::FileWrite);
                let mut text = String::new();
                io::stdin()
                    .lock()
                    .take(legion_protocol::files::MAX_DOCUMENT as u64 + 1)
                    .read_to_string(&mut text)?;
                ensure!(
                    text.len() <= legion_protocol::files::MAX_DOCUMENT,
                    "Texto demasiado largo"
                );
                FileOp::Save {
                    path,
                    revision,
                    text,
                }
            }
        };
        let mut client = Live::open_with_proof(db, profile, root, requested, Some(proof))?;
        let project = client.project();
        let reply = client.call(Command::Files { project, operation })?;
        match &reply {
            Reply::Directory { project: p, .. }
            | Reply::Document { project: p, .. }
            | Reply::FileSaved { project: p, .. }
                if *p == project =>
            {
                return show(&reply);
            }
            _ => bail!("Respuesta de archivos incompatible"),
        }
    }
    if let Action::Cycle(cmd) = action {
        return crate::cycle::live(db, profile, root, cmd, requested);
    }
    match action {
        Action::Thread(cmd) => {
            requested.engine.insert(Cap::Chat);
            if cmd.project_provider() {
                requested.engine.insert(Cap::Settings);
            }
            let proof = if cmd.external()? {
                requested.engine.insert(Cap::ExternalChat);
                Some(proof(profile, "--issue-chat")?)
            } else {
                None
            };
            return crate::thread::live::run(
                Live::open_with_proof(db, profile, root, requested, proof)?,
                root,
                cmd,
            );
        }
        Action::Goal(_) | Action::History { .. } => {}
        Action::Remember { .. }
        | Action::Recall { .. }
        | Action::Forget { .. }
        | Action::Memory { .. } => {
            requested.engine.insert(Cap::Memory);
        }
        Action::Mode(_) | Action::Chat { .. } | Action::Effort(_) => {
            requested.engine.insert(Cap::Settings);
        }
        _ => return Err(legion_protocol::ErrorCode::ProfileBusy.into()),
    }
    let mut client = Live::open(db, profile, root, requested)?;
    match action {
        Action::Mode(_) | Action::Chat { .. } | Action::Effort(_) => {
            settings::run(settings::Config::Host(client), action, root)
        }
        _ => run(&mut client, action),
    }
}

#[derive(clap::Subcommand)]
pub enum Files {
    List {
        #[arg(default_value = "")]
        path: String,
        #[arg(long)]
        after: Option<String>,
    },
    Read {
        path: String,
    },
    /// El texto UTF-8 sigue a la primera línea del permiso en stdin
    Save {
        path: String,
        #[arg(long)]
        revision: String,
    },
}

#[derive(clap::Subcommand)]
pub enum Git {
    /// Prepara un archivo de la copia de trabajo
    Stage {
        path: String,
        #[arg(long)]
        confirm: Option<String>,
    },
    /// Retira un cambio del índice sin tocar el archivo
    Unstage {
        path: String,
        #[arg(long)]
        confirm: Option<String>,
    },
    /// Confirma exclusivamente el índice revisado
    Commit {
        #[arg(short, long)]
        message: String,
        #[arg(long)]
        confirm: Option<String>,
    },
    /// Publica HEAD en la misma rama de origin sin forzar
    Publish {
        #[arg(long)]
        confirm: Option<String>,
    },
    Status,
    Diff {
        #[arg(long)]
        staged: bool,
        path: String,
    },
}

impl Git {
    fn mutation(&self) -> Option<(legion_protocol::git::Mutation, Option<String>)> {
        use legion_protocol::git::Mutation as M;
        Some(match self {
            Git::Stage { path, confirm } => (M::Stage { path: path.clone() }, confirm.clone()),
            Git::Unstage { path, confirm } => (M::Unstage { path: path.clone() }, confirm.clone()),
            Git::Commit { message, confirm } => (
                M::Commit {
                    message: message.clone(),
                },
                confirm.clone(),
            ),
            Git::Publish { confirm } => (M::Publish, confirm.clone()),
            _ => return None,
        })
    }
}
fn git(mut client: Live, cmd: Git) -> Result<()> {
    use legion_protocol::git::{GitOp, Side};
    let project = client.project();
    let mut cursor = None;
    let mut entries = Vec::new();
    let mut text = String::new();
    loop {
        let operation = match &cmd {
            Git::Stage { .. } | Git::Unstage { .. } | Git::Commit { .. } | Git::Publish { .. } => {
                unreachable!()
            }
            Git::Status => GitOp::Status { cursor },
            Git::Diff { staged, path } => GitOp::Diff {
                path: path.clone(),
                side: if *staged {
                    Side::Staged
                } else {
                    Side::Worktree
                },
                cursor,
            },
        };
        match client.call(Command::Git { project, operation })? {
            Reply::GitStatus {
                project: p,
                branch,
                head,
                changes,
                next,
            } if p == project && matches!(cmd, Git::Status) => {
                entries.extend(changes);
                if next.is_none() {
                    return show(
                        &json!({"project":project,"branch":branch,"head":head,"changes":entries}),
                    );
                }
                cursor = next;
            }
            Reply::GitDiff {
                project: p,
                side,
                binary,
                patch,
                next,
            } if p == project && matches!(cmd, Git::Diff { .. }) => {
                text.push_str(&patch);
                if next.is_none() {
                    return show(
                        &json!({"project":project,"side":side,"binary":binary,"patch":text}),
                    );
                }
                cursor = next;
            }
            _ => bail!("Respuesta Git incompatible"),
        }
    }
}

#[test]
fn permissions_are_bounded_and_leave_the_payload_intact() {
    let id = uuid::Uuid::new_v4();
    let data = format!("{id}\r\n  título\nsegunda línea\n");
    let mut input = io::BufReader::new(data.as_bytes());
    assert_eq!(parse_proof(&mut input).unwrap(), id);
    let mut tail = String::new();
    input.read_to_string(&mut tail).unwrap();
    assert_eq!(tail, "  título\nsegunda línea\n");
    assert_eq!(parse_proof(&mut id.to_string().as_bytes()).unwrap(), id);
    let excessive = format!("{id}{}\n", " ".repeat(10000));
    let mut bytes = excessive.as_bytes();
    let err = parse_proof(&mut bytes).unwrap_err();
    assert_eq!(err.to_string(), "permission_denied");
    assert_eq!(bytes.len(), excessive.len() - 65);
    for invalid in [b"".as_slice(), b"\n", b"\xff", b"invalid permission\n"] {
        assert_eq!(
            parse_proof(&mut &invalid[..]).unwrap_err().to_string(),
            "permission_denied"
        );
    }
}

#[test]
fn goal_json_matches_cold_serialization_for_every_state() {
    use legion::State::*;
    for state in [
        Queued, Paused, Cancelled, Running, Review, Failed, Applied, Rejected,
    ] {
        let goal = legion::Goal {
            id: 17,
            objective: "Revisión 🐐".into(),
            state,
        };
        assert_eq!(
            goal_json(goal.id, &goal.objective, state.name()),
            serde_json::to_value(&goal).unwrap()
        );
    }
}
