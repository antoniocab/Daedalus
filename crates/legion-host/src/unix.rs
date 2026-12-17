use crate::transport::{Channel, Transport};
use anyhow::{Result, ensure};
use legion_protocol::{
    Command, Reply, Request, Response, VERSION, capabilities::Capabilities, line, send,
};
use std::{
    fs,
    io::BufReader,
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
fn connect(profile: &Path) -> Result<UnixStream> {
    private_dir(profile)?;
    let socket = profile.join(SOCKET);
    let mut child = None;
    for _ in 0..100 {
        if socket.try_exists()? {
            let meta = socket.symlink_metadata()?;
            ensure!(
                meta.file_type().is_socket() && meta.uid() == rustix::process::geteuid().as_raw(),
                "Socket inválido"
            );
            if let Ok(stream) = UnixStream::connect(&socket) {
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                return Ok(stream);
            }
        }
        if child.is_none() {
            let exe = std::env::current_exe()?.with_file_name("legion-host");
            child = Some(
                Process::new(exe)
                    .arg("--profile")
                    .arg(profile)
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
        thread::sleep(Duration::from_millis(30));
    }
    anyhow::bail!("Legion no respondió. Comprueba los permisos y la longitud de la ruta del perfil")
}

impl Channel for UnixStream {
    fn negotiated(&self) -> io::Result<()> {
        self.set_read_timeout(None)
    }
}

pub struct Local {
    listener: UnixListener,
    socket: PathBuf,
    _owner: fs::File,
}
impl Local {
    pub fn bind(profile: &Path) -> Result<Option<Self>> {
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
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Some(Self {
            listener,
            socket,
            _owner: owner,
        }))
    }
}
impl Drop for Local {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}
impl Transport for Local {
    type Stream = UnixStream;
    fn accept(&self) -> io::Result<Option<UnixStream>> {
        match self.listener.accept() {
            Ok((s, _)) => {
                s.set_nonblocking(false)?;
                s.set_read_timeout(Some(Duration::from_secs(5)))?;
                s.set_write_timeout(Some(Duration::from_secs(5)))?;
                Ok(Some(s))
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }
}

fn receive(stream: &mut BufReader<UnixStream>, id: Uuid) -> Result<Response> {
    let frame = line(stream)?.ok_or_else(|| anyhow::anyhow!("Canal cerrado"))?;
    let response: Response = serde_json::from_slice(&frame)?;
    ensure!(
        response.version == VERSION && response.request == Some(id),
        "Respuesta incompatible"
    );
    Ok(response)
}
fn call(stream: &mut BufReader<UnixStream>, command: Command) -> Result<Response> {
    let req = Request::new(command);
    send(stream.get_mut(), &req)?;
    receive(stream, req.request)
}
fn session(profile: &Path) -> Result<(BufReader<UnixStream>, Response)> {
    let mut stream = BufReader::new(connect(profile)?);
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
pub fn diagnose(profile: &Path, check_stream: bool) -> Result<Response> {
    let (mut stream, ready) = session(profile)?;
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
        let (mut stream, _) = session(profile)?;
        let req = Request::new(Command::Watch {
            project,
            task,
            after,
        });
        send(stream.get_mut(), &req)?;
        let mut completed = false;
        loop {
            match receive(&mut stream, req.request)?.result {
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
