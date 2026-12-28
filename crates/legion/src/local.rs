//! Shared file policies for local credentials and transient project data.
use anyhow::{Result, ensure};
use std::{fs::File, path::Path};

pub fn regular(path: &Path) -> Result<File> {
    #[cfg(unix)]
    let file: File = {
        use rustix::fs::{Mode, OFlags, open};
        open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )?
        .into()
    };
    #[cfg(not(unix))]
    let file = {
        ensure!(path.symlink_metadata()?.is_file(), "Archivo inválido");
        File::open(path)?
    };
    ensure!(file.metadata()?.is_file(), "Archivo irregular");
    Ok(file)
}

pub fn private(path: &Path) -> Result<File> {
    let file = regular(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = file.metadata()?;
        ensure!(
            m.nlink() == 1
                && m.uid() == rustix::process::geteuid().as_raw()
                && m.mode() & 0o077 == 0,
            "Usa un archivo propio sin enlaces y con chmod 600"
        );
    }
    Ok(file)
}

pub fn scratch() -> std::io::Result<tempfile::TempDir> {
    let mut b = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        b.permissions(std::fs::Permissions::from_mode(0o700));
    }
    b.tempdir()
}

#[cfg(unix)]
#[test]
fn private_descriptor_and_scratch() -> Result<()> {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    let dir = scratch()?;
    assert_eq!(dir.path().metadata()?.permissions().mode() & 0o077, 0);
    let p = dir.path().join("input");
    fs::write(&p, b"fixture")?;
    fs::set_permissions(&p, fs::Permissions::from_mode(0o600))?;
    private(&p)?;
    let link = dir.path().join("link");
    symlink(&p, &link)?;
    assert!(private(&link).is_err());
    fs::hard_link(&p, dir.path().join("alias"))?;
    assert!(private(&p).is_err());
    Ok(())
}

pub fn check_path(path: &str) -> Result<()> {
    for part in path.split('/') {
        let s = part.to_lowercase();
        ensure!(
            !s.is_empty()
                && !s.contains(['\\', ':'])
                && !s.ends_with(['.', ' '])
                && !s.chars().any(char::is_control)
                && !matches!(
                    s.as_str(),
                    ".git"
                        | ".ssh"
                        | ".aws"
                        | ".npmrc"
                        | ".pypirc"
                        | "target"
                        | "node_modules"
                        | ".venv"
                        | "__pycache__"
                        | "id_rsa"
                        | "id_ed25519"
                        | "credentials.json"
                )
                && (!s.starts_with(".env") || s == ".env.example")
                && ![
                    ".key",
                    ".pem",
                    ".p12",
                    ".sqlite",
                    ".sqlite3",
                    ".db",
                    ".daedalus-key"
                ]
                .iter()
                .any(|e| s.ends_with(e)),
            "Ruta no portable o sensible · {part}"
        );
    }
    Ok(())
}
