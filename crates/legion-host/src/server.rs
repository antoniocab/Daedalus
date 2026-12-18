use crate::{journal::Journal, workspace::Workspace};
use anyhow::Result;
use legion_host::transport::{Channel, Transport};
use legion_protocol::ErrorCode;
use legion_protocol::{
    Command, Reply, Request, Response, VERSION,
    capabilities::{Capabilities, EngineCapability},
    line, send,
};
use std::{
    io::{BufReader, ErrorKind},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
type Grants = std::collections::HashMap<uuid::Uuid, Capabilities>;
type Ticket = Arc<Mutex<Grants>>;
type Shared = Arc<Mutex<Option<Journal>>>;
const TICK: Duration = Duration::from_millis(500);
const IDLE: Duration = Duration::from_secs(2);

fn access<T>(state: &Shared, path: &Path, f: impl FnOnce(&Journal) -> Result<T>) -> Result<T> {
    let mut guard = state.lock().unwrap();
    if guard.is_none() {
        *guard = Some(Journal::open(path)?)
    }
    f(guard.as_ref().unwrap())
}

fn serve(
    stream: impl Channel,
    state: Shared,
    path: &Path,
    ticket: Ticket,
    workspace: Arc<Workspace>,
) -> Result<()> {
    let mut reader = BufReader::new(stream);
    let mut session: Option<Capabilities> = None;
    while let Some(frame) = line(&mut reader)? {
        let Ok(req) = serde_json::from_slice::<Request>(&frame) else {
            send(
                reader.get_mut(),
                &Response {
                    version: VERSION,
                    request: None,
                    result: Reply::error(ErrorCode::InvalidRequest),
                },
            )?;
            break;
        };
        let mut reply = |result| {
            send(
                reader.get_mut(),
                &Response {
                    version: VERSION,
                    request: Some(req.request),
                    result,
                },
            )
        };
        if req.version != VERSION {
            reply(Reply::error(ErrorCode::IncompatibleVersion))?;
            break;
        }
        if matches!(req.command, Command::Hello | Command::Negotiate { .. }) {
            if session.is_some() {
                reply(Reply::error(ErrorCode::AlreadyNegotiated))?;
                break;
            }
            let mut offered = Capabilities::diagnostic();
            let granted = match req.command {
                Command::Hello => offered,
                Command::Negotiate { requested, proof } => {
                    offered.engine.extend([
                        EngineCapability::Workspace,
                        EngineCapability::Memory,
                        EngineCapability::Settings,
                    ]);
                    if let Some(key) = proof {
                        let grant = ticket.lock().unwrap().remove(&key);
                        let Some(grant) = grant else {
                            reply(Reply::error(ErrorCode::PermissionDenied))?;
                            break;
                        };
                        offered.engine.extend(grant.engine);
                        offered.permissions = grant.permissions;
                    }
                    offered.negotiate(&requested)
                }
                _ => unreachable!(),
            };
            let mut capabilities = Vec::<String>::new();
            if granted.engine.contains(&EngineCapability::Tasks) {
                capabilities.extend(
                    ["diagnostic.start", "diagnostic.watch", "diagnostic.cancel"].map(String::from),
                );
                if granted.permissions.approve {
                    capabilities.push("diagnostic.approve".into());
                }
            }
            if granted.engine.contains(&EngineCapability::Workspace) {
                capabilities.extend(
                    [
                        "project.open",
                        "project.next",
                        "goal.add",
                        "goal.create",
                        "goal.next",
                        "goal.change",
                        "goal.event",
                    ]
                    .map(String::from),
                );
            }
            if granted.engine.contains(&EngineCapability::Memory) {
                capabilities.extend(
                    [
                        "memory.remember",
                        "memory.recall",
                        "memory.forget",
                        "memory.evidence",
                    ]
                    .map(String::from),
                );
            }
            if granted.engine.contains(&EngineCapability::Settings) {
                capabilities.extend(
                    [
                        "settings.get",
                        "settings.set_mode",
                        "settings.set_effort",
                        "settings.compare_effort",
                    ]
                    .map(String::from),
                );
            }
            if granted.engine.contains(&EngineCapability::Workspace) {
                capabilities.push("cycle.show".into());
                if granted.engine.contains(&EngineCapability::RunCycles) {
                    capabilities.extend(["cycle.run", "cycle.cancel"].map(String::from));
                }
                if granted.engine.contains(&EngineCapability::Decisions) {
                    if granted.permissions.approve {
                        capabilities.extend(["cycle.approve", "cycle.reject"].map(String::from));
                    }
                    if granted.permissions.apply {
                        capabilities.push("cycle.apply".into());
                    }
                }
            }
            reply(Reply::Ready {
                pid: std::process::id(),
                capabilities,
                granted: granted.clone(),
            })?;
            session = Some(granted);
            reader.get_ref().negotiated()?;
            continue;
        }
        let Some(granted) = &session else {
            reply(Reply::error(ErrorCode::HelloRequired))?;
            break;
        };
        let required = match req.command {
            Command::Memory { .. } => EngineCapability::Memory,
            Command::Settings { .. } => EngineCapability::Settings,
            Command::Hello | Command::Negotiate { .. } => unreachable!(),
            Command::Cycle { .. }
            | Command::ProjectOpen { .. }
            | Command::ProjectNext { .. }
            | Command::GoalCreate { .. }
            | Command::GoalAdd { .. }
            | Command::GoalChange { .. }
            | Command::GoalNext { .. }
            | Command::GoalEvent { .. } => EngineCapability::Workspace,
            Command::Approve { .. }
            | Command::Apply { .. }
            | Command::Start { .. }
            | Command::Cancel { .. }
            | Command::Watch { .. } => EngineCapability::Tasks,
        };
        if !granted.engine.contains(&required) {
            reply(Reply::error(ErrorCode::PermissionDenied))?;
            continue;
        }
        match req.command {
            Command::Hello | Command::Negotiate { .. } => unreachable!(),
            Command::Cycle { project, operation } => {
                reply(workspace.cycle(project, operation, granted))?
            }
            command @ (Command::Memory { .. }
            | Command::Settings { .. }
            | Command::ProjectOpen { .. }
            | Command::ProjectNext { .. }
            | Command::GoalCreate { .. }
            | Command::GoalAdd { .. }
            | Command::GoalChange { .. }
            | Command::GoalNext { .. }
            | Command::GoalEvent { .. }) => reply(workspace.handle(command))?,
            Command::Approve { project, task } if granted.permissions.approve => {
                reply(access(&state, path, |j| j.acknowledge(project, task))?)?
            }
            Command::Approve { .. } | Command::Apply { .. } => {
                reply(Reply::error(ErrorCode::PermissionDenied))?
            }
            Command::Start {
                project,
                thread,
                task,
            } => reply(access(&state, path, |j| j.start(project, thread, task))?)?,
            Command::Cancel { project, task } => {
                reply(access(&state, path, |j| j.cancel(project, task))?)?
            }
            Command::Watch {
                project,
                task,
                mut after,
            } => {
                if after > i64::MAX as u64 {
                    reply(Reply::error(ErrorCode::InvalidCursor))?;
                    continue;
                }
                loop {
                    let Some(next) = access(&state, path, |j| j.next(project, task, after))? else {
                        thread::sleep(Duration::from_millis(30));
                        continue;
                    };
                    match next {
                        Reply::Event { seq, .. } => {
                            after = seq;
                            reply(next)?;
                        }
                        _ => {
                            reply(next)?;
                            break;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn run(
    transport: impl Transport,
    profile: &Path,
    database: std::path::PathBuf,
    proof: Grants,
) -> Result<()> {
    let workspace = Arc::new(Workspace::new(database));
    // Give the launching client time to review a proposal and redeem its tickets.
    let idle = if proof.values().any(|grant| !grant.engine.is_empty()) {
        Duration::from_secs(120)
    } else {
        IDLE
    };
    let ticket = Arc::new(Mutex::new(proof));
    let state: Shared = Arc::new(Mutex::new(None));
    let mut last = Instant::now();
    let mut tick = last;
    let mut active = false;
    loop {
        match transport.accept()? {
            Some(stream) => {
                last = Instant::now();
                if Arc::strong_count(&state) <= 32 {
                    let client = Arc::clone(&state);
                    let path = profile.join("diagnostics.sqlite3");
                    let ticket = Arc::clone(&ticket);
                    let workspace = Arc::clone(&workspace);
                    thread::spawn(move || {
                        if let Err(e) = serve(stream, client, &path, ticket, workspace)
                            && !matches!(
                                e.downcast_ref::<std::io::Error>().map(|err| err.kind()),
                                Some(ErrorKind::BrokenPipe | ErrorKind::ConnectionReset)
                            )
                        {
                            eprintln!("Sesión cerrada · {e}")
                        }
                    });
                }
            }
            None => thread::sleep(Duration::from_millis(15)),
        }
        if tick.elapsed() >= TICK {
            let guard = state.lock().unwrap();
            active = if let Some(j) = guard.as_ref() {
                j.tick()?
            } else {
                false
            };
            tick = Instant::now();
        }
        if active || Arc::strong_count(&state) > 1 || Arc::strong_count(&workspace) > 1 {
            last = Instant::now()
        }
        if last.elapsed() >= idle {
            break;
        }
    }
    Ok(())
}
