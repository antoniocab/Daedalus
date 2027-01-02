use crate::profile::{DatabaseLease, default_db, lock_path, normalize};
use crate::transport::{Channel, Transport};
use anyhow::{Result, ensure};
use legion_protocol::{
    Command, Reply, Request, Response, VERSION, capabilities::Capabilities, line, send,
};
use std::{
    fs,
    io::{BufReader, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    path::Path,
    process::{Command as Process, Stdio},
    thread,
    time::Duration,
};
use std::{
    io::{self, ErrorKind},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
};
use uuid::Uuid;
pub const SOCKET: &str = "host.sock";
const MARKER: &str = ".legion-host-db";

// The private marker identifies the live database, never determines ownership.
// A stale marker is only removed under the profile lock. Never unlink user files.
fn remove_marker(path: &Path) -> io::Result<()> {
    match fs::read_link(path) {
        Ok(target)
            if target
                .as_os_str()
                .as_encoded_bytes()
                .ends_with(b"-legion.lock") =>
        {
            fs::remove_file(path)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        _ => Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "Marcador del perfil ocupado",
        )),
    }
}

pub fn private_dir(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute(),
        "Se requiere una ruta absoluta de perfil"
    );
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_dir()
            && meta.uid() == rustix::process::geteuid().as_raw()
            && meta.mode() & 0o077 == 0,
        "El perfil debe ser privado (0700) y pertenecer al usuario"
    );
    Ok(())
}
pub fn selected_db(profile: &Path, db: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = db {
        return normalize(path);
    }
    if let Ok(default) = default_db()
        && default.with_file_name("ipc").canonicalize().ok().as_deref()
            == Some(profile.canonicalize()?.as_path())
    {
        return normalize(&default);
    }
    normalize(&profile.join("legion.sqlite3"))
}
fn existing(profile: &Path, selected: &Path) -> Result<Option<UnixStream>> {
    let socket = profile.join(SOCKET);
    if socket.try_exists()? {
        let meta = socket.symlink_metadata()?;
        ensure!(
            meta.file_type().is_socket() && meta.uid() == rustix::process::geteuid().as_raw(),
            "Socket inválido"
        );
        if let Ok(stream) = UnixStream::connect(&socket) {
            let active = fs::read_link(profile.join(MARKER))?;
            ensure!(
                active == lock_path(selected),
                "El perfil activo pertenece a otra base de datos"
            );
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            stream.set_write_timeout(Some(Duration::from_secs(5)))?;
            return Ok(Some(stream));
        }
    }
    Ok(None)
}
fn connect(profile: &Path, db: Option<&Path>) -> Result<UnixStream> {
    private_dir(profile)?;
    let selected = selected_db(profile, db)?;
    let mut child: Option<std::process::Child> = None;
    for _ in 0..100 {
        if let Some(stream) = existing(profile, &selected)? {
            return Ok(stream);
        }
        if child.is_none() {
            let exe = std::env::current_exe()?.with_file_name("legion-host");
            child = Some(
                Process::new(exe)
                    .arg("--profile")
                    .arg(profile)
                    .arg("--db")
                    .arg(&selected)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| {
                        anyhow::anyhow!(
                            "No se pudo iniciar legion-host. Compila el workspace completo. {e}"
                        )
                    })?,
            );
        }
        if let Some(process) = child.as_mut()
            && let Some(status) = process.try_wait()?
            && !status.success()
        {
            if status.code() == Some(75) {
                return Err(anyhow::anyhow!(legion_protocol::ErrorCode::ProfileBusy));
            }
            anyhow::bail!("No se pudo arrancar legion-host ({status})")
        }
        thread::sleep(Duration::from_millis(30));
    }
    anyhow::bail!("Legion no respondió. Comprueba los permisos y la longitud de la ruta del perfil")
}

impl Channel for UnixStream {
    fn disconnect_handle(&self) -> io::Result<Box<dyn Fn() + Send + Sync>> {
        let socket = self.try_clone()?;
        Ok(Box::new(move || {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }))
    }
    fn rejection_timeout(&self) -> io::Result<()> {
        self.set_read_timeout(Some(Duration::from_millis(10)))
    }

    fn negotiated(&self) -> io::Result<()> {
        self.set_read_timeout(None)
    }
}

pub struct Local {
    listener: UnixListener,
    socket: PathBuf,
    database: DatabaseLease,
    _journal: DatabaseLease,
    _owner: fs::File,
}
impl Local {
    pub fn database_path(&self) -> &Path {
        self.database.path()
    }

    pub fn bind(profile: &Path, db: Option<&Path>) -> Result<Option<Self>> {
        private_dir(profile)?;
        let owner = fs::File::open(profile)?;
        match owner.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        let socket = profile.join(SOCKET);
        if let Ok(meta) = socket.symlink_metadata() {
            ensure!(meta.file_type().is_socket(), "Ruta de socket ocupada");
            fs::remove_file(&socket)?;
        }
        let database = DatabaseLease::host(&selected_db(profile, db)?)?;
        let journal_path = profile.join("diagnostics.sqlite3");
        ensure!(
            !journal_path.is_symlink(),
            "Registro de diagnóstico enlazado"
        );
        let journal = DatabaseLease::host(&journal_path)?;
        // Bind only after both leases are held. No SQLite connection needed for hello.
        let marker = profile.join(MARKER);
        remove_marker(&marker)?;
        std::os::unix::fs::symlink(lock_path(database.path()), marker)?;
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Some(Self {
            listener,
            socket,
            database,
            _journal: journal,
            _owner: owner,
        }))
    }
}
impl Drop for Local {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
        let _ = remove_marker(&self.socket.with_file_name(MARKER));
    }
}
impl Transport for Local {
    type Stream = UnixStream;
    fn accept(&self) -> io::Result<Option<UnixStream>> {
        match self.listener.accept() {
            Ok((s, _)) => {
                // A peer may disconnect before accept. On macOS setting socket
                // options can then fail with EINVAL. Discard only that session.
                let timeout = Some(Duration::from_secs(5));
                if let Err(e) = s
                    .set_nonblocking(false)
                    .and_then(|_| s.set_read_timeout(timeout))
                    .and_then(|_| s.set_write_timeout(timeout))
                {
                    if matches!(
                        e.kind(),
                        ErrorKind::InvalidInput
                            | ErrorKind::NotConnected
                            | ErrorKind::ConnectionReset
                            | ErrorKind::BrokenPipe
                    ) {
                        return Ok(None);
                    }
                    return Err(e);
                }
                Ok(Some(s))
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }
}

fn receive(stream: &mut BufReader<UnixStream>, id: Uuid, handshake: bool) -> Result<Response> {
    receive_reply(stream, id, handshake, false)
}
fn receive_reply(
    stream: &mut BufReader<UnixStream>,
    id: Uuid,
    handshake: bool,
    pages: bool,
) -> Result<Response> {
    let frame = line(stream)?.ok_or_else(|| anyhow::anyhow!("Canal cerrado"))?;
    let response = Response::decode(&frame, stream, pages)?;
    // Only a rejection at admission can precede a complete request.
    if handshake
        && response.version == VERSION
        && response.request.is_none_or(|request| request == id)
        && let Reply::Error {
            code: legion_protocol::ErrorCode::ConnectionLimit,
        } = response.result
    {
        return Err(legion_protocol::ErrorCode::ConnectionLimit.into());
    }
    ensure!(
        response.version == VERSION && response.request == Some(id),
        "Respuesta incompatible"
    );
    Ok(response)
}
fn call(stream: &mut BufReader<UnixStream>, command: Command) -> Result<Response> {
    let handshake = matches!(command, Command::Negotiate { .. } | Command::Hello);
    let req = Request::new(command);
    if let Err(e) = send(stream.get_mut(), &req) {
        // A busy host may have already sent the rejection and closed its end.
        if !handshake
            || !matches!(
                e.downcast_ref::<io::Error>().map(io::Error::kind),
                Some(ErrorKind::BrokenPipe | ErrorKind::ConnectionReset)
            )
        {
            return Err(e);
        }
    }
    receive(stream, req.request, handshake)
}
fn session(profile: &Path, db: Option<&Path>) -> Result<(BufReader<UnixStream>, Response)> {
    let mut stream = BufReader::new(connect(profile, db)?);
    let response = call(
        &mut stream,
        Command::Negotiate {
            requested: Capabilities::diagnostic(),
            proof: None,
        },
    )?;
    ensure!(
        matches!(&response.result,Reply::Ready{granted,..} if granted==&Capabilities::diagnostic()),
        "Negociación incompatible"
    );
    Ok((stream, response))
}
pub fn diagnose(profile: &Path, db: Option<&Path>, check_stream: bool) -> Result<Response> {
    let (mut stream, ready) = session(profile, db)?;
    if check_stream {
        let project = Uuid::new_v4();
        let task = Uuid::new_v4();
        let thread = Uuid::new_v4();
        ensure!(
            matches!(
                call(
                    &mut stream,
                    Command::Start {
                        project,
                        thread,
                        task
                    }
                )?
                .result,
                Reply::Accepted { duplicate: false }
            ),
            "Inicio fallido"
        );
        let first = call(
            &mut stream,
            Command::Watch {
                project,
                task,
                after: 0,
            },
        )?;
        let Reply::Event {
            seq: mut after,
            state,
            ..
        } = first.result
        else {
            anyhow::bail!("Falta el primer evento")
        };
        ensure!(state == "running" && after > 0, "Evento inicial inválido");
        drop(stream);
        let (mut stream, _) = session(profile, db)?;
        let req = Request::new(Command::Watch {
            project,
            task,
            after,
        });
        send(stream.get_mut(), &req)?;
        let mut completed = false;
        loop {
            match receive(&mut stream, req.request, false)?.result {
                Reply::End if completed => break,
                Reply::Event {
                    seq,
                    project: p,
                    task: t,
                    thread: h,
                    state,
                    ..
                } if seq > after && (p, t, h) == (project, task, thread) => {
                    after = seq;
                    completed = state == "completed";
                }
                _ => anyhow::bail!("Reanudación inválida"),
            }
        }
        eprintln!("Secuencia recuperada sin duplicados · {after}");
    }
    Ok(ready)
}

/// Read-only discovery. Do not start a helper, open a project or request a ticket.
pub fn providers(profile: &Path, db: Option<&Path>) -> Result<legion_protocol::providers::Catalog> {
    match query_providers(profile, db, Command::Providers {})? {
        Reply::Providers { catalog } => Ok(catalog),
        _ => Err(legion_protocol::ErrorCode::InvalidRequest.into()),
    }
}
pub fn check_provider(
    profile: &Path,
    db: Option<&Path>,
    query: legion_protocol::providers::Probe,
) -> Result<legion_protocol::providers::Availability> {
    match query_providers(profile, db, Command::ProviderCheck { query })? {
        Reply::ProviderCheck { availability } => Ok(availability),
        _ => Err(legion_protocol::ErrorCode::InvalidRequest.into()),
    }
}
fn query_providers(profile: &Path, db: Option<&Path>, command: Command) -> Result<Reply> {
    use legion_protocol::{ErrorCode, capabilities::EngineCapability};
    ensure!(profile.is_dir(), ErrorCode::ProfileBusy);
    private_dir(profile)?;
    let socket = existing(profile, &selected_db(profile, db)?)?.ok_or(ErrorCode::ProfileBusy)?;
    let mut stream = BufReader::new(socket);
    let mut requested = Capabilities::default();
    requested.engine.insert(EngineCapability::Providers);
    match call(
        &mut stream,
        Command::Negotiate {
            requested: requested.clone(),
            proof: None,
        },
    )?
    .result
    {
        Reply::Ready {
            granted,
            capabilities,
            ..
        } if granted == requested => {
            if matches!(command, Command::ProviderCheck { .. })
                && !capabilities.iter().any(|c| c == "providers.check")
            {
                return Err(ErrorCode::IncompatibleVersion.into());
            }
        }
        Reply::Error { code } => return Err(code.into()),
        _ => return Err(ErrorCode::PermissionDenied.into()),
    }
    match call(&mut stream, command)?.result {
        Reply::Error { code } => Err(code.into()),
        other => Ok(other),
    }
}

/// Client of an already running host. Never spawn a process or retry a command.
pub struct Live {
    pages: bool,
    stream: Option<BufReader<UnixStream>>,
    project: Uuid,
}

impl Live {
    pub fn open(
        db: &Path,
        profile: Option<&Path>,
        root: &Path,
        requested: Capabilities,
    ) -> Result<Self> {
        Self::open_with_proof(db, profile, root, requested, None)
    }
    pub fn open_with_proof(
        db: &Path,
        profile: Option<&Path>,
        root: &Path,
        requested: Capabilities,
        proof: Option<Uuid>,
    ) -> Result<Self> {
        use legion_protocol::ErrorCode;
        let db = normalize(db)?;
        let parent = db.parent().ok_or(ErrorCode::ProfileBusy)?;
        let mut candidates = match profile {
            Some(path) => vec![path.to_owned()],
            None => vec![parent.join("ipc"), parent.to_owned()],
        };
        if profile.is_none()
            && let Ok(default) = default_db()
        {
            candidates.push(default.with_file_name("ipc"));
        }
        let mut found = None;
        for path in candidates {
            if !path.join(SOCKET).try_exists()? {
                continue;
            }
            if fs::read_link(path.join(MARKER)).ok().as_ref() != Some(&lock_path(&db)) {
                ensure!(
                    profile.is_none(),
                    "El perfil activo pertenece a otra base de datos"
                );
                continue;
            }
            private_dir(&path)?;
            if let Some(stream) = existing(&path, &db)? {
                found = Some(stream);
                break;
            }
        }
        let mut stream = BufReader::new(found.ok_or(ErrorCode::ProfileBusy)?);
        let ready = call(
            &mut stream,
            Command::Negotiate {
                requested: requested.clone(),
                proof,
            },
        )?;
        let pages = match ready.result {
            Reply::Ready { granted, pages, .. } if granted == requested => pages,
            Reply::Error { code } => return Err(code.into()),
            _ => return Err(ErrorCode::PermissionDenied.into()),
        };
        let root = root
            .canonicalize()?
            .into_os_string()
            .into_string()
            .map_err(|_| ErrorCode::InvalidRequest)?;
        let project = match call(&mut stream, Command::ProjectOpen { root: root.clone() })?.result {
            Reply::Project {
                project,
                root: actual,
            } if actual == root => project,
            Reply::Error {
                code: ErrorCode::ProjectIdentityConflict,
            } => {
                return Err(anyhow::anyhow!(ErrorCode::ProjectIdentityConflict).context(
                    "Cierra el host y consulta backup links antes de vincular el proyecto",
                ));
            }
            Reply::Error { code } => return Err(code.into()),
            _ => anyhow::bail!("Respuesta de proyecto incompatible"),
        };
        Ok(Self {
            pages,
            stream: Some(stream),
            project,
        })
    }
    pub fn project(&self) -> Uuid {
        self.project
    }
    /// Consume this connection so unread frames cannot leak into a later call.
    /// The caller checkpoints each sequence only after its sink accepts the event.
    pub fn watch_chat(
        mut self,
        thread: Uuid,
        mut after: u64,
        mut sink: impl FnMut(&Reply) -> Result<()>,
    ) -> Result<u64> {
        use legion_protocol::ErrorCode;
        ensure!(i64::try_from(after).is_ok(), ErrorCode::InvalidCursor);
        let req = Request::new(Command::ChatWatch {
            project: self.project,
            thread,
            after,
        });
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| anyhow::anyhow!("Reconecta con Legion"))?;
        send(stream.get_mut(), &req)?;
        loop {
            let frame = receive(&mut stream, req.request, false)?.result;
            match &frame {
                Reply::ChatEvent {
                    project,
                    thread: id,
                    seq,
                    ..
                } if *project == self.project
                    && *id == thread
                    && after.checked_add(1) == Some(*seq) =>
                {
                    sink(&frame)?;
                    after = *seq;
                }
                Reply::ChatPending {
                    project,
                    thread: id,
                    after: cursor,
                } if *project == self.project && *id == thread && *cursor == after => {}
                Reply::End => return Ok(after),
                Reply::Error { code } => return Err((*code).into()),
                _ => anyhow::bail!("Secuencia o identidad de chat incompatible"),
            }
        }
    }

    /// Read one snapshot and finish only its immutable objective. A chunk from
    /// another project, goal, version of the catalog or cursor is never joined.
    pub fn goal_status(&mut self, goal: i64) -> Result<Reply> {
        use legion_protocol::ErrorCode;
        let project = self.project;
        let mut reply = self.call(Command::GoalStatus { project, goal })?;
        let Reply::GoalStatus {
            project: owner,
            goal: id,
            view: Some(ref mut view),
            ..
        } = reply
        else {
            return Err(ErrorCode::IncompatibleVersion.into());
        };
        ensure!(owner == project && goal == id, ErrorCode::UnknownTask);
        while let Some(offset) = view.next {
            ensure!(
                offset == view.objective.len() && offset > 0,
                ErrorCode::InvalidCursor
            );
            let uuid = view.uuid;
            let Reply::GoalText {
                project: p,
                goal: g,
                uuid: u,
                offset: start,
                chunk,
                next,
            } = self.call(Command::GoalText {
                project,
                goal,
                uuid,
                offset,
            })?
            else {
                return Err(ErrorCode::InvalidRequest.into());
            };
            ensure!((p, g, u) == (project, goal, uuid), ErrorCode::UnknownTask);
            ensure!(
                start == offset && !chunk.is_empty(),
                ErrorCode::InvalidCursor
            );
            view.objective.push_str(&chunk);
            view.next = next;
        }
        Ok(reply)
    }

    pub fn call(&mut self, command: Command) -> Result<Reply> {
        let timeout = match &command {
            Command::Usage { .. } => Some(Duration::from_secs(25)),
            Command::Instances {
                operation: legion_protocol::instances::Operation::Register { .. },
                ..
            } => Some(Duration::from_secs(35)),
            Command::Cycle {
                operation:
                    legion_protocol::cycle::CycleOp::Reconcile { .. }
                    | legion_protocol::cycle::CycleOp::Apply { .. },
                ..
            }
            | Command::GitChange { .. }
            | Command::Git { .. } => Some(Duration::from_secs(180)),
            _ => None,
        };
        let write = matches!(
            command,
            Command::Cycle {
                operation: legion_protocol::cycle::CycleOp::Reconcile {
                    confirm: Some(_),
                    ..
                } | legion_protocol::cycle::CycleOp::Apply { .. },
                ..
            } | Command::Instances {
                operation: legion_protocol::instances::Operation::Register { .. },
                ..
            } | Command::Files {
                operation: legion_protocol::files::FileOp::Save { .. },
                ..
            } | Command::GitChange {
                confirm: Some(_),
                ..
            }
        );
        let mut request = Request::new(command);
        request.pages = self.pages && request.command.supports_pages();
        let wire = request.encode()?;
        // A transport failure may leave a partial frame or a late reply.
        // Keep the socket only after a complete exchange.
        let mut stream = self
            .stream
            .take()
            .ok_or_else(|| anyhow::anyhow!("Reconecta con Legion"))?;
        let mut previous = None;
        if let Some(duration) = timeout {
            previous = stream.get_ref().read_timeout()?;
            stream.get_ref().set_read_timeout(Some(duration))?;
        }
        let result = (|| {
            stream.get_mut().write_all(&wire)?;
            stream.get_mut().flush()?;
            receive_reply(&mut stream, request.request, false, request.pages)
        })();
        let restored = if timeout.is_some() {
            stream.get_ref().set_read_timeout(previous)
        } else {
            Ok(())
        };
        let response = match result {
            Err(_) if write => return Err(legion_protocol::ErrorCode::OperationUncertain.into()),
            other => other?,
        };
        if restored.is_ok() {
            self.stream = Some(stream);
        }
        match response.result {
            Reply::Error { code } => Err(code.into()),
            reply => Ok(reply),
        }
    }
}

/// Only a dedicated group leader may supervise its descendants this way.
pub fn watch_owner() -> Result<()> {
    watch_barrier().map(drop)
}

pub fn watch_barrier() -> Result<std::sync::mpsc::Receiver<()>> {
    watch_barrier_with(|| {})
}

pub fn watch_barrier_with(
    cleanup: impl FnOnce() + Send + 'static,
) -> Result<std::sync::mpsc::Receiver<()>> {
    use rustix::process::{Signal, getpgrp, getpid, kill_process_group};
    use std::io::Read;
    let group = getpgrp();
    ensure!(
        group == getpid(),
        "El worker requiere un grupo de procesos privado"
    );
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut byte = [0];
        while io::stdin().read_exact(&mut byte).is_ok() && byte == [1] && tx.try_send(()).is_ok() {}
        cleanup();
        let _ = kill_process_group(group, Signal::KILL);
    });
    Ok(rx)
}

#[test]
fn slow_operations_restore_the_interactive_timeout() -> Result<()> {
    let (a, b) = UnixStream::pair()?;
    a.set_read_timeout(Some(Duration::from_secs(5)))?;
    let probe = a.try_clone()?;
    let project = Uuid::new_v4();
    let mut live = Live {
        pages: false,
        stream: Some(BufReader::new(a)),
        project,
    };
    let peer = thread::spawn(move || {
        let mut reader = BufReader::new(b);
        for (i, seconds) in [25, 180, 180, 180, 35, 5].into_iter().enumerate() {
            let req: Request =
                serde_json::from_slice(&line(&mut reader).unwrap().unwrap()).unwrap();
            assert_eq!(
                probe.read_timeout().unwrap(),
                Some(Duration::from_secs(seconds))
            );
            send(
                reader.get_mut(),
                &Response {
                    version: VERSION,
                    request: Some(req.request),
                    result: if i == 1 {
                        Reply::error(legion_protocol::ErrorCode::PermissionDenied)
                    } else {
                        Reply::End
                    },
                },
            )
            .unwrap();
        }
    });
    live.call(Command::Usage {
        project,
        refresh: None,
    })?;
    let err = live
        .call(Command::Git {
            project,
            operation: legion_protocol::git::GitOp::Status { cursor: None },
        })
        .unwrap_err();
    assert_eq!(
        err.downcast_ref::<legion_protocol::ErrorCode>(),
        Some(&legion_protocol::ErrorCode::PermissionDenied)
    );
    use legion_protocol::cycle::CycleOp;
    for operation in [
        CycleOp::Apply {
            goal: 1,
            token: "fixture".into(),
        },
        CycleOp::Reconcile {
            goal: 1,
            confirm: None,
        },
    ] {
        live.call(Command::Cycle { project, operation })?;
    }
    live.call(Command::Instances {
        project,
        operation: serde_json::from_str(
            r#"{"action":"register","alias":"demo","current_account":true,"target":{"adapter":"codex","role":"chat"}}"#,
        )?,
    })?;
    live.call(Command::Providers {})?;
    peer.join().unwrap();
    assert_eq!(
        live.stream.as_ref().unwrap().get_ref().read_timeout()?,
        Some(Duration::from_secs(5))
    );
    Ok(())
}

#[test]
fn git_disconnect_discards_stream_without_retry() -> Result<()> {
    let (a, b) = UnixStream::pair()?;
    let project = Uuid::new_v4();
    let mut live = Live {
        pages: false,
        stream: Some(BufReader::new(a)),
        project,
    };
    let peer = thread::spawn(move || {
        let mut reader = BufReader::new(b);
        assert!(line(&mut reader).unwrap().is_some());
    });
    assert!(
        live.call(Command::Git {
            project,
            operation: legion_protocol::git::GitOp::Status { cursor: None }
        })
        .is_err()
    );
    peer.join().unwrap();
    assert!(live.stream.is_none());
    assert!(live.call(Command::Providers {}).is_err());
    Ok(())
}

#[test]
fn only_admission_accepts_uncorrelated_connection_limit() -> Result<()> {
    use legion_protocol::ErrorCode;
    let (a, mut b) = UnixStream::pair()?;
    let mut stream = BufReader::new(a);
    let id = Uuid::new_v4();
    for (handshake, request, code, busy) in [
        (true, None, ErrorCode::ConnectionLimit, true),
        (false, None, ErrorCode::ConnectionLimit, false),
        (
            true,
            Some(Uuid::new_v4()),
            ErrorCode::ConnectionLimit,
            false,
        ),
        (true, None, ErrorCode::PermissionDenied, false),
    ] {
        send(
            &mut b,
            &Response {
                version: VERSION,
                request,
                result: Reply::error(code),
            },
        )?;
        let err = receive(&mut stream, id, handshake).unwrap_err();
        if busy {
            assert_eq!(
                err.downcast_ref::<ErrorCode>(),
                Some(&ErrorCode::ConnectionLimit)
            );
        } else {
            assert_eq!(err.to_string(), "Respuesta incompatible");
        }
    }
    Ok(())
}
