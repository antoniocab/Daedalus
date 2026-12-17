use super::*;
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
pub fn diagnose(profile: &Path) -> Result<Response> {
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
            if let Ok(mut stream) = UnixStream::connect(&socket) {
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                let hello = Request::new(Command::Hello);
                send(&mut stream, &hello)?;
                let frame = line(&mut BufReader::new(stream))?
                    .ok_or_else(|| anyhow::anyhow!("Canal cerrado"))?;
                let response: Response = serde_json::from_slice(&frame)?;
                ensure!(
                    response.version == VERSION
                        && response.request == Some(hello.request)
                        && matches!(response.result, Reply::Ready { .. }),
                    "Respuesta incompatible"
                );
                return Ok(response);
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
