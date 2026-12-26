use crate::{Action, GoalCmd, show};
use anyhow::{Result, bail, ensure};
use legion_host::unix::Live;
use legion_protocol::{Command, GoalAction, Reply, project::MemoryOp};
use serde_json::json;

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
                    eprintln!("Advertencia: respuesta truncada");
                }
                goals.push(goal_json(goal, &objective, &state));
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
    if let Action::Git(cmd) = action {
        use std::io::{self, BufRead, IsTerminal, Read};
        ensure!(
            profile.is_some() && !io::stdin().is_terminal(),
            "Usa --host-profile y pasa el permiso de --issue-git por stdin"
        );
        let mut proof = String::new();
        io::stdin().lock().take(64).read_line(&mut proof)?;
        requested.engine.insert(Cap::Git);
        let client =
            Live::open_with_proof(db, profile, root, requested, Some(proof.trim().parse()?))?;
        return git(client, cmd);
    }
    if let Action::Files(cmd) = action {
        use legion_protocol::files::FileOp;
        use std::io::{self, BufRead, IsTerminal, Read};
        ensure!(
            profile.is_some() && !io::stdin().is_terminal(),
            "Usa --host-profile y pasa el permiso por stdin"
        );
        let mut input = io::stdin().lock();
        let mut proof = String::new();
        input.by_ref().take(64).read_line(&mut proof)?;
        requested.engine.insert(Cap::Files);
        let operation = match cmd {
            Files::List { path, after } => FileOp::List { path, after },
            Files::Read { path } => FileOp::Read { path },
            Files::Save { path, revision } => {
                requested.engine.insert(Cap::FileWrite);
                let mut text = String::new();
                input
                    .take(legion_protocol::MAX_FRAME as u64 + 1)
                    .read_to_string(&mut text)?;
                ensure!(
                    text.len() < legion_protocol::MAX_FRAME,
                    "Texto demasiado largo"
                );
                FileOp::Save {
                    path,
                    revision,
                    text,
                }
            }
        };
        let mut client =
            Live::open_with_proof(db, profile, root, requested, Some(proof.trim().parse()?))?;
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
                use std::io::{self, IsTerminal};
                ensure!(
                    profile.is_some() && !io::stdin().is_terminal(),
                    "Usa --host-profile y proporciona el permiso de --issue-chat por stdin"
                );
                let mut line = String::new();
                io::stdin().read_line(&mut line)?;
                requested.engine.insert(Cap::ExternalChat);
                Some(
                    line.trim()
                        .parse()
                        .map_err(|_| legion_protocol::ErrorCode::PermissionDenied)?,
                )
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
    Status,
    Diff {
        #[arg(long)]
        staged: bool,
        path: String,
    },
}

fn git(mut client: Live, cmd: Git) -> Result<()> {
    use legion_protocol::git::{GitOp, Side};
    let project = client.project();
    let mut cursor = None;
    let mut entries = Vec::new();
    let mut text = String::new();
    loop {
        let operation = match &cmd {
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
