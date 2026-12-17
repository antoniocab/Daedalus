use crate::journal::Journal;
use anyhow::{Result, ensure};
use legion_protocol::{
    Command, Reply, Request, Response, VERSION, line, send,
    unix::{SOCKET, private_dir},
};
use std::{
    fs,
    io::{BufReader, ErrorKind},
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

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

fn serve(mut stream: UnixStream, state: Shared, path: &Path) -> Result<()> {
    // Darwin can inherit O_NONBLOCK from the listener on accept.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut ready = false;
    while let Some(frame) = line(&mut reader)? {
        let Ok(req) = serde_json::from_slice::<Request>(&frame) else {
            send(
                &mut stream,
                &Response {
                    version: VERSION,
                    request: None,
                    result: Reply::error("invalid_request"),
                },
            )?;
            break;
        };
        let mut reply = |result| {
            send(
                &mut stream,
                &Response {
                    version: VERSION,
                    request: Some(req.request),
                    result,
                },
            )
        };
        if req.version != VERSION {
            reply(Reply::error("incompatible_version"))?;
            break;
        }
        if matches!(req.command, Command::Hello) {
            reply(Reply::Ready {
                pid: std::process::id(),
                capabilities: ["diagnostic.start", "diagnostic.watch", "diagnostic.cancel"]
                    .map(String::from)
                    .to_vec(),
            })?;
            ready = true;
            reader.get_ref().set_read_timeout(None)?;
            continue;
        }
        if !ready {
            reply(Reply::error("hello_required"))?;
            break;
        }
        match req.command {
            Command::Hello => unreachable!(),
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
                    reply(Reply::error("invalid_cursor"))?;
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

pub fn run(profile: &Path) -> Result<()> {
    private_dir(profile)?;
    let lock = fs::File::open(profile)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    let socket = profile.join(SOCKET);
    if let Ok(meta) = socket.symlink_metadata() {
        ensure!(meta.file_type().is_socket(), "Ruta de socket ocupada");
        fs::remove_file(&socket)?;
    }
    let listener = UnixListener::bind(&socket)?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    let state: Shared = Arc::new(Mutex::new(None));
    let mut last = Instant::now();
    let mut tick = last;
    let mut active = false;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                last = Instant::now();
                if Arc::strong_count(&state) <= 32 {
                    let client = Arc::clone(&state);
                    let path = profile.join("diagnostics.sqlite3");
                    thread::spawn(move || {
                        if let Err(e) = serve(stream, client, &path)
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
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(e.into()),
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
        if active || Arc::strong_count(&state) > 1 {
            last = Instant::now()
        }
        if last.elapsed() >= IDLE {
            break;
        }
    }
    drop(listener);
    fs::remove_file(socket)?;
    Ok(())
}
