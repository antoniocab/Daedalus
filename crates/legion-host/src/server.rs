mod authority;
pub(crate) use authority::start as tickets;
mod control;
use crate::{journal::Journal, workspace::Workspace};
use anyhow::Result;
use legion_client::transport::{Channel, Transport};
use legion_protocol::ErrorCode;
use legion_protocol::{
    Command, Reply, Request, Response, VERSION,
    capabilities::{Capabilities, EngineCapability},
    line, send,
    session::Permission,
};
use std::{
    io::{BufReader, ErrorKind, Write},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
type Grants =
    std::collections::HashMap<uuid::Uuid, (Capabilities, Option<crate::workspace::files::Root>)>;
type Ticket = Arc<Mutex<authority::Tickets>>;
type Shared = Arc<Mutex<Option<Journal>>>;
const MAX_SESSIONS: usize = 32;
const TICK: Duration = Duration::from_millis(500);
const IDLE: Duration = Duration::from_secs(2);

fn access<T>(state: &Shared, path: &Path, f: impl FnOnce(&Journal) -> Result<T>) -> Result<T> {
    let mut guard = state
        .lock()
        .map_err(|_| anyhow::anyhow!("Catálogo interrumpido"))?;
    if guard.is_none() {
        *guard = Some(Journal::open(path)?)
    }
    f(guard
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("Catálogo ausente"))?)
}

type Scope = Option<(std::path::PathBuf, uuid::Uuid)>;

// The socket never accepts a path, model selection or command to run.
fn watch_chat(
    db: &Path,
    project: uuid::Uuid,
    thread: uuid::Uuid,
    mut after: u64,
    reply: &mut impl FnMut(Reply) -> Result<()>,
) -> Result<()> {
    use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
    if after > i64::MAX as u64 {
        return reply(Reply::error(ErrorCode::InvalidCursor));
    }
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let args = params![project.to_string(), thread.to_string()];
    if !conn
        .prepare("SELECT 1 FROM chat_sessions WHERE project=? AND id=?")?
        .exists(args)?
    {
        return reply(Reply::error(ErrorCode::UnknownThread));
    }
    let end: u64 = conn.query_row(
        "SELECT COALESCE(max(seq),0) FROM chat_events WHERE project=? AND session=?",
        args,
        |r| r.get(0),
    )?;
    if after > end {
        return reply(Reply::error(ErrorCode::InvalidCursor));
    }
    let mut next=conn.prepare("SELECT seq,created,body FROM chat_events WHERE project=? AND session=? AND seq>? ORDER BY seq LIMIT 1")?;
    let mut last = conn.prepare(
        "SELECT body FROM chat_events WHERE project=? AND session=? ORDER BY seq DESC LIMIT 1",
    )?;
    let mut idle = Instant::now();
    loop {
        if let Some((seq, created, raw)) = next
            .query_row(
                params![project.to_string(), thread.to_string(), after],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)),
            )
            .optional()?
        {
            reply(Reply::ChatEvent {
                project,
                thread,
                seq,
                created,
                body: serde_json::from_str(&raw)?,
            })?;
            after = seq;
            idle = Instant::now();
        } else {
            let current = last.query_row(args, |r| r.get::<_, String>(0)).optional()?;
            let active = current
                .map(|raw| serde_json::from_str::<serde_json::Value>(&raw))
                .transpose()?
                .is_some_and(|b| {
                    matches!(
                        b["kind"].as_str(),
                        Some("user" | "recall" | "delta" | "tool")
                    )
                });
            if !active {
                return reply(Reply::End);
            }
            if idle.elapsed() >= Duration::from_secs(2) {
                reply(Reply::ChatPending {
                    project,
                    thread,
                    after,
                })?;
                idle = Instant::now();
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn serve(
    stream: impl Channel,
    state: Shared,
    path: &Path,
    scope: Scope,
    ticket: Ticket,
    workspace: Arc<Workspace>,
    background: Arc<std::sync::atomic::AtomicBool>,
) -> Result<()> {
    let mut owner: Option<Arc<authority::Controller>> = None;
    let mut control = control::Control::default();
    control.background = background;
    let mut reader = BufReader::new(stream);
    let mut file_root = None;
    let mut refreshed = false;
    let mut snapshot = None;
    let mut desktop = crate::workspace::desktop::Session::default();
    let mut terminal = crate::workspace::terminal::Session::default();
    let mut session: Option<Capabilities> = None;
    while let Some(frame) = line(&mut reader)? {
        let Ok(req) = Request::decode(&frame, &mut reader, session.is_some()) else {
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
        // The controller may have been revoked while reading the last page.
        if owner.as_ref().is_some_and(|c| c.revoked()) {
            break;
        }
        let respond = |reader: &mut BufReader<_>, result| -> Result<()> {
            let wire = Response {
                version: VERSION,
                request: Some(req.request),
                result,
            }
            .encode(req.pages)?;
            Write::write_all(reader.get_mut(), &wire)?;
            Write::flush(reader.get_mut())?;
            Ok(())
        };
        if req.version != VERSION {
            respond(&mut reader, Reply::error(ErrorCode::IncompatibleVersion))?;
            break;
        }
        if matches!(req.command, Command::Hello | Command::Negotiate { .. }) {
            if session.is_some() {
                respond(&mut reader, Reply::error(ErrorCode::AlreadyNegotiated))?;
                break;
            }
            let mut offered = Capabilities::diagnostic();
            if scope.is_some() {
                offered.engine.insert(EngineCapability::Memory);
            }
            let granted = match req.command {
                Command::Hello => offered,
                Command::Negotiate { requested, proof } => {
                    if scope.is_none() {
                        offered.engine.extend([
                            EngineCapability::Providers,
                            EngineCapability::Workspace,
                            EngineCapability::Memory,
                            EngineCapability::Settings,
                            EngineCapability::Chat,
                        ]);
                    }
                    if let Some(key) = proof {
                        let grant = ticket
                            .lock()
                            .map_err(|_| anyhow::anyhow!("Permisos interrumpidos"))?
                            .redeem(key, reader.get_ref(), &mut owner)?;
                        let Some((grant, root)) = grant else {
                            respond(&mut reader, Reply::error(ErrorCode::PermissionDenied))?;
                            break;
                        };
                        file_root = root;
                        offered.engine.extend(grant.engine);
                        offered.desktop.extend(grant.desktop);
                        offered.permissions = grant.permissions;
                    }
                    let mut granted = offered.negotiate(&requested);
                    if !granted.engine.contains(&EngineCapability::Workspace) {
                        granted.engine.remove(&EngineCapability::SessionControl);
                    }
                    granted
                }
                _ => unreachable!(),
            };
            let mut capabilities = Vec::<String>::new();
            for cap in &granted.desktop {
                use legion_protocol::capabilities::DesktopCapability::*;
                capabilities.push(
                    match cap {
                        OpenExternal => "desktop.open_external",
                        Reveal => "desktop.reveal",
                        ComputerUse => "desktop.simulate_clock",
                    }
                    .into(),
                );
            }
            if granted.engine.contains(&EngineCapability::Usage) {
                capabilities.push("usage.read".into());
            }
            if granted.engine.contains(&EngineCapability::RefreshUsage) {
                capabilities.push("usage.refresh".into());
            }
            if granted.engine.contains(&EngineCapability::Instances) {
                capabilities.push("instances.manage".into());
            }
            if granted.engine.contains(&EngineCapability::Terminal) {
                capabilities.extend(
                    [
                        "terminal.open",
                        "terminal.read",
                        "terminal.write",
                        "terminal.resize",
                        "terminal.interrupt",
                        "terminal.processes",
                        "terminal.stop_job",
                        "terminal.close",
                    ]
                    .map(String::from),
                );
            }
            if granted.engine.contains(&EngineCapability::Git) {
                capabilities.extend(["git.status", "git.diff", "git.review"].map(String::from));
                use legion_protocol::git::MutationKind::*;
                for (kind, name) in [
                    (Stage, "git.stage"),
                    (Discard, "git.discard"),
                    (Unstage, "git.unstage"),
                    (Commit, "git.commit"),
                    (Publish, "git.publish"),
                ] {
                    if kind.allowed(&granted) {
                        capabilities.push(name.into());
                    }
                }
            }
            if granted.engine.contains(&EngineCapability::Files) {
                capabilities.extend(["files.list", "files.read"].map(String::from));
                if granted.engine.contains(&EngineCapability::FileWrite) {
                    capabilities.push("files.save".into());
                }
            }
            if granted.engine.contains(&EngineCapability::Providers) {
                capabilities.push("providers.list".into());
                capabilities.push("providers.check".into());
            }
            if granted.engine.contains(&EngineCapability::Tasks) {
                capabilities.extend(
                    ["diagnostic.start", "diagnostic.watch", "diagnostic.cancel"].map(String::from),
                );
                if granted.permissions.approve {
                    capabilities.push("diagnostic.approve".into());
                }
            }
            if granted.engine.contains(&EngineCapability::Chat)
                || (scope.is_some() && granted.engine.contains(&EngineCapability::Memory))
            {
                capabilities.push("chat.watch".into());
            }
            if granted.engine.contains(&EngineCapability::Workspace) {
                capabilities.extend(
                    [
                        "project.open",
                        "project.next",
                        "goal.add",
                        "goal.text",
                        "goal.view",
                        "goal.create",
                        "goal.next",
                        "goal.change",
                        "goal.event",
                    ]
                    .map(String::from),
                );
            }
            if scope.is_none() && granted.engine.contains(&EngineCapability::Memory) {
                if granted.engine.contains(&EngineCapability::Chat) {
                    capabilities
                        .extend(["memory.decide", "memory.delete_thread"].map(String::from));
                }
                capabilities.extend(
                    [
                        "memory.notebook",
                        "memory.revise",
                        "memory.remember",
                        "memory.recall",
                        "memory.forget",
                        "memory.evidence",
                    ]
                    .map(String::from),
                );
            }
            if granted.engine.contains(&EngineCapability::Chat) {
                if granted.engine.contains(&EngineCapability::ExternalChat) {
                    capabilities.push("chat.send_provider".into());
                    capabilities.push("chat.share_files".into());
                }
                capabilities.extend(
                    [
                        "chat.preview_provider",
                        "chat.create",
                        "chat.next",
                        "chat.info",
                        "chat.event",
                        "chat.draft",
                        "chat.send_local",
                        "chat.cancel",
                        "chat.archive",
                        "chat.compact",
                        "chat.clear",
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
                capabilities.push("cycle.reconcile".into());
                for permission in Permission::ALL {
                    if permission.allowed_cycle(&granted) {
                        capabilities.extend(permission.actions().iter().copied().map(String::from));
                    }
                }
                capabilities.extend(["session.status", "goal.status"].map(String::from));
            }
            if granted.engine.contains(&EngineCapability::SessionControl) {
                capabilities.extend(
                    [
                        "session.request_permission",
                        "session.revoke_permission",
                        "session.background",
                    ]
                    .map(String::from),
                );
            }
            respond(
                &mut reader,
                Reply::Ready {
                    pages: true,
                    pid: std::process::id(),
                    capabilities,
                    granted: granted.clone(),
                },
            )?;
            session = Some(granted);
            reader.get_ref().negotiated()?;
            continue;
        }
        let mut reply = |result| respond(&mut reader, result);
        let Some(granted) = &session else {
            reply(Reply::error(ErrorCode::HelloRequired))?;
            break;
        };
        if let Some(result) = control.handle(
            &req.command,
            granted,
            &workspace,
            path.parent().ok_or(ErrorCode::StorageError)?,
        ) {
            reply(result)?;
            continue;
        }
        if let Command::Chat {
            operation:
                legion_protocol::chat::ChatOp::SendProvider {
                    context: Some(ctx), ..
                },
            ..
        } = &req.command
            && ctx.recall.is_some()
            && (scope.is_some() || !granted.engine.contains(&EngineCapability::Memory))
        {
            reply(Reply::error(ErrorCode::PermissionDenied))?;
            continue;
        }
        if granted.engine.contains(&EngineCapability::SessionControl)
            && let Some((project, needed)) = Permission::required(&req.command)
        {
            reply(control.execute(req.command, &workspace, project, needed))?;
            continue;
        }
        use legion_protocol::project::MemoryOp;
        if matches!(
            &req.command,
            Command::Memory {
                operation: MemoryOp::Decide { .. }
                    | MemoryOp::DeleteThread { .. }
                    | MemoryOp::Notebook { thread: Some(_) },
                ..
            }
        ) && !granted.engine.contains(&EngineCapability::Chat)
        {
            reply(Reply::error(ErrorCode::PermissionDenied))?;
            continue;
        }
        if scope.is_some() && matches!(req.command, Command::Memory { .. }) {
            reply(Reply::error(ErrorCode::PermissionDenied))?;
            continue;
        }
        if let Command::Desktop { project, operation } = req.command {
            let Some(root) = file_root
                .as_ref()
                .filter(|_| scope.is_none() && granted.desktop.contains(&operation.capability()))
            else {
                reply(Reply::error(ErrorCode::PermissionDenied))?;
                continue;
            };
            reply(desktop.handle(&workspace, root, project, operation))?;
            continue;
        }
        let required = match req.command {
            Command::SessionStatus {}
            | Command::RequestPermission { .. }
            | Command::ReleasePermission {}
            | Command::RevokePermission {}
            | Command::Background { .. }
            | Command::Desktop { .. } => unreachable!(),
            Command::Providers {} | Command::ProviderCheck { .. } => EngineCapability::Providers,
            Command::Usage {
                refresh: Some(_), ..
            } => EngineCapability::RefreshUsage,
            Command::Usage { .. } => EngineCapability::Usage,
            Command::Instances { .. } => EngineCapability::Instances,
            Command::Terminal { .. } => EngineCapability::Terminal,
            Command::GitChange { .. } | Command::Git { .. } => EngineCapability::Git,
            Command::Files { .. } => EngineCapability::Files,
            Command::Memory { .. } => EngineCapability::Memory,
            Command::Settings { .. } => EngineCapability::Settings,
            Command::Chat { .. } => EngineCapability::Chat,
            Command::ChatWatch { .. } if scope.is_none() => EngineCapability::Chat,
            Command::ChatWatch { .. } => EngineCapability::Memory,
            Command::Hello | Command::Negotiate { .. } => unreachable!(),
            Command::Cycle { .. }
            | Command::ProjectOpen { .. }
            | Command::ProjectNext { .. }
            | Command::GoalCreate { .. }
            | Command::GoalAdd { .. }
            | Command::GoalChange { .. }
            | Command::GoalStatus { .. }
            | Command::GoalText { .. }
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
            Command::SessionStatus {}
            | Command::RequestPermission { .. }
            | Command::ReleasePermission {}
            | Command::RevokePermission {}
            | Command::Background { .. }
            | Command::Desktop { .. } => unreachable!(),
            Command::Hello | Command::Negotiate { .. } => unreachable!(),
            Command::ProviderCheck { query } => {
                reply(match legion_runtime::adapters::inspect(&query) {
                    Ok(availability) => Reply::ProviderCheck { availability },
                    Err(e) => Reply::error(e),
                })?
            }
            Command::Providers {} => reply(Reply::Providers {
                catalog: legion_protocol::providers::BUILTIN.clone(),
            })?,
            Command::Chat { project, operation } => {
                if matches!(
                    operation,
                    legion_protocol::chat::ChatOp::SendProvider { preview: false, .. }
                ) && !session
                    .as_mut()
                    .is_some_and(|s| s.engine.remove(&EngineCapability::ExternalChat))
                {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                }
                reply(workspace.chat(project, operation))?
            }
            Command::Usage { project, refresh } => {
                let Some(root) = file_root.as_ref() else {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                };
                if refresh.is_some() && std::mem::replace(&mut refreshed, true) {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                }
                reply(workspace.usage(root, project, refresh))?
            }
            Command::Instances { project, operation } => {
                let Some(root) = file_root.as_ref() else {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                };
                reply(workspace.instances(root, project, operation))?
            }
            Command::Terminal { project, operation } => {
                let Some(root) = file_root.as_ref() else {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                };
                reply(terminal.handle(&workspace, root, project, operation))?
            }
            Command::GitChange {
                project,
                change,
                confirm,
            } => {
                let Some(root) = file_root.as_ref() else {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                };
                if confirm.is_some() && !session.as_mut().is_some_and(|s| change.kind().consume(s))
                {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                }
                snapshot = None;
                reply(workspace.git_change(root, project, change, confirm))?
            }
            Command::Git { project, operation } => {
                let Some(root) = file_root.as_ref() else {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                };
                reply(workspace.git(root, project, operation, &mut snapshot))?
            }
            Command::Files { project, operation } => {
                let Some(root) = file_root.as_ref() else {
                    reply(Reply::error(ErrorCode::PermissionDenied))?;
                    continue;
                };
                reply(workspace.files(
                    root,
                    project,
                    operation,
                    granted.engine.contains(&EngineCapability::FileWrite),
                ))?
            }
            Command::Cycle { project, operation } => {
                reply(workspace.cycle(project, operation, |p| p.allowed_cycle(granted)))?
            }
            Command::GoalStatus { project, goal } => {
                let active = control.current(project, &workspace);
                reply(workspace.goal_view(project, goal, |permission| {
                    if granted.engine.contains(&EngineCapability::SessionControl) {
                        active == Some(permission)
                    } else {
                        permission.allowed_cycle(granted)
                    }
                }))?
            }
            command @ (Command::Memory { .. }
            | Command::Settings { .. }
            | Command::ProjectOpen { .. }
            | Command::ProjectNext { .. }
            | Command::GoalCreate { .. }
            | Command::GoalAdd { .. }
            | Command::GoalChange { .. }
            | Command::GoalText { .. }
            | Command::GoalNext { .. }
            | Command::GoalEvent { .. }) => reply(workspace.handle(command))?,
            Command::Approve { project, task } if granted.permissions.approve => {
                reply(access(&state, path, |j| j.acknowledge(project, task))?)?
            }
            Command::Approve { .. } | Command::Apply { .. } => {
                reply(Reply::error(ErrorCode::PermissionDenied))?
            }
            Command::ChatWatch {
                project,
                thread,
                after,
            } => match &scope {
                None => workspace.follow_chat(project, thread, after, &mut reply)?,
                Some((path, allowed)) if project == *allowed => {
                    if watch_chat(path, project, thread, after, &mut reply).is_err() {
                        reply(Reply::error(ErrorCode::ChatUnavailable))?;
                    }
                }
                _ => reply(Reply::error(ErrorCode::ChatDenied))?,
            },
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

// Never allocate a session, redeem a ticket, or wait for a whole frame here.
// A silent or fragmented peer gets a connection-level error without a request ID.
fn reject_overflow(mut stream: impl Channel) {
    #[derive(serde::Deserialize)]
    struct Header {
        request: uuid::Uuid,
    }
    let mut buf = [0; legion_protocol::MAX_FRAME + 1];
    let request = stream
        .rejection_timeout()
        .ok()
        .and_then(|_| stream.read(&mut buf).ok())
        .and_then(|n| {
            serde_json::from_slice::<Header>(buf[..n].split(|b| *b == b'\n').next()?).ok()
        })
        .map(|header| header.request);
    let _ = send(
        &mut stream,
        &Response {
            version: VERSION,
            request,
            result: Reply::error(ErrorCode::ConnectionLimit),
        },
    );
}

pub fn run(
    transport: impl Transport,
    profile: &Path,
    database: std::path::PathBuf,
    ticket: Ticket,
    scope: Scope,
    cabra_delay: Duration,
    quota_roots: Vec<std::path::PathBuf>,
) -> Result<()> {
    let mut ws = Workspace::new(database, cabra_delay);
    ws.quota_roots = quota_roots;
    let workspace = Arc::new(ws);
    let _scheduler = workspace.start_scheduler()?;
    // Give the launching client time to review a proposal and redeem its tickets.
    let idle = if ticket
        .lock()
        .map_err(|_| anyhow::anyhow!("Permisos interrumpidos"))?
        .grants
        .values()
        .any(|(grant, _)| {
            grant
                .engine
                .iter()
                .any(|c| *c != EngineCapability::SessionControl)
                || !grant.desktop.is_empty()
        }) {
        Duration::from_secs(120)
    } else {
        IDLE
    };
    let background = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let state: Shared = Arc::new(Mutex::new(None));
    let mut last = Instant::now();
    let mut tick = last;
    let mut active = false;
    let mut saturated = false;
    loop {
        match transport.accept()? {
            Some(stream) => {
                last = Instant::now();
                // One reference belongs to this loop, one to each active session.
                if Arc::strong_count(&state) <= MAX_SESSIONS {
                    saturated = false;
                    let client = Arc::clone(&state);
                    let path = profile.join("diagnostics.sqlite3");
                    let scope = scope.clone();
                    let ticket = Arc::clone(&ticket);
                    let workspace = Arc::clone(&workspace);
                    let background = background.clone();
                    thread::spawn(move || {
                        if let Err(e) =
                            serve(stream, client, &path, scope, ticket, workspace, background)
                            && !matches!(
                                e.downcast_ref::<std::io::Error>().map(|err| err.kind()),
                                Some(ErrorKind::BrokenPipe | ErrorKind::ConnectionReset)
                            )
                        {
                            eprintln!("Sesión cerrada · {e}")
                        }
                    });
                } else {
                    if !saturated {
                        eprintln!("IPC · {}", ErrorCode::ConnectionLimit);
                        saturated = true;
                    }
                    reject_overflow(stream);
                }
            }
            None => thread::sleep(Duration::from_millis(15)),
        }
        if tick.elapsed() >= TICK {
            let guard = state
                .lock()
                .map_err(|_| anyhow::anyhow!("Catálogo interrumpido"))?;
            active = if let Some(j) = guard.as_ref() {
                j.tick()?
            } else {
                false
            };
            tick = Instant::now();
        }
        if active || Arc::strong_count(&state) > 1 || workspace.has_workers() {
            last = Instant::now()
        }
        let timeout = if background.load(std::sync::atomic::Ordering::Acquire) {
            Duration::from_secs(300)
        } else {
            idle
        };
        if last.elapsed() >= timeout {
            // A tick can replace a pending timer with a new worker. Recheck
            // ownership after looking at the durable queue, not just before.
            // The desktop redeems proofs through a private pipe, not grants.
            // Give it time to reconnect, but release the profile promptly on EOF.
            let launching = last.elapsed() < Duration::from_secs(120)
                && ticket
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Control interrumpido"))?
                    .launcher_open;
            if launching {
                continue;
            }
            if workspace.scheduled_work()? {
                last = Instant::now();
            } else if Arc::strong_count(&workspace) == 1 {
                break;
            }
        }
    }
    Ok(())
}

#[test]
fn poisoned_catalog_returns_error_before_open() {
    let shared: Shared = Arc::new(Mutex::new(None));
    let state = shared.clone();
    assert!(
        thread::spawn(move || {
            let _guard = state.lock().unwrap();
            panic!("simulated failure")
        })
        .join()
        .is_err()
    );
    let result = access(&shared, Path::new(":memory:"), |_| Ok(()));
    assert!(result.unwrap_err().to_string().contains("interrumpido"));
}

#[test]
#[ignore = "Local SQLite, waits for three heartbeat intervals"]
fn legacy_watch_survives_six_seconds_of_silence() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("chat.db");
    let mut store = legion::Store::open(&db, dir.path())?;
    let project = store.project_id().parse()?;
    let id = store.new_thread("local".into(), None)?;
    use legion::chat::{Body, Draft};
    store.chat_append(
        id,
        &Body::User {
            request: uuid::Uuid::new_v4(),
            provider: "local".into(),
            message: Draft {
                text: "hello".into(),
                attachments: vec![],
            },
            history: false,
            shared_files: false,
            context_digest: None,
            revision: None,
        },
    )?;
    let mut rejected = false;
    watch_chat(&db, project, id, 2, &mut |reply| {
        rejected = matches!(
            reply,
            Reply::Error {
                code: ErrorCode::InvalidCursor
            }
        );
        Ok(())
    })?;
    assert!(rejected);
    let mut heartbeats = 0;
    let mut ended = false;
    watch_chat(&db, project, id, 1, &mut |reply| {
        match reply {
            Reply::ChatPending { after: 1, .. } => {
                heartbeats += 1;
                if heartbeats == 3 {
                    store.chat_append(id, &Body::Cancelled)?;
                }
            }
            Reply::ChatEvent { seq: 2, .. } => {}
            Reply::End => ended = true,
            _ => anyhow::bail!("unexpected frame"),
        }
        Ok(())
    })?;
    assert!(ended && heartbeats == 3);
    Ok(())
}
