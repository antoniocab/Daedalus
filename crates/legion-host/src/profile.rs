use anyhow::{Context, Result, bail};
use legion_protocol::ErrorCode;
use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub fn default_db() -> Result<PathBuf> {
    let dir = if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"))
    } else if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
    }
    .context("Indica el archivo SQLite mediante --db")?;
    Ok(dir.join("Daedalus/legion.sqlite3"))
}

/// Shared between cooperating cold commands; exclusive while the host is live.
/// Never unlink a sidecar: replacing its inode would split the lock domain.
#[must_use]
#[derive(Debug)]
pub struct DatabaseLease {
    _file: File,
    path: PathBuf,
}

impl DatabaseLease {
    pub fn host(db: &Path) -> Result<Self> {
        Self::acquire(db, true)
    }
    pub fn cold(db: &Path) -> Result<Self> {
        Self::acquire(db, false)
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn acquire(db: &Path, exclusive: bool) -> Result<Self> {
        let path = normalize(db)?;
        let file = open_lock(&lock_path(&path))?;
        match if exclusive {
            file.try_lock()
        } else {
            file.try_lock_shared()
        } {
            Ok(()) => Ok(Self { _file: file, path }),
            Err(TryLockError::WouldBlock) => Err(anyhow::anyhow!(ErrorCode::ProfileBusy)),
            Err(err) => Err(err.into()),
        }
    }
}

pub(crate) fn lock_path(path: &Path) -> PathBuf {
    let mut name: OsString = path.as_os_str().to_owned();
    name.push("-legion.lock");
    PathBuf::from(name)
}

pub(crate) fn normalize(db: &Path) -> Result<PathBuf> {
    if db == Path::new(":memory:") || db.as_os_str().is_empty() {
        bail!("Se requiere una ruta de base de datos en disco");
    }
    if db.as_os_str().as_encoded_bytes().starts_with(b"file:") {
        bail!("no se admiten URI file: de SQLite: {}", db.display());
    }
    match fs::canonicalize(db) {
        Ok(path) => {
            let meta = fs::metadata(&path)?;
            if !meta.is_file() {
                bail!(
                    "la base de datos no es un archivo regular: {}",
                    db.display()
                );
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if meta.nlink() > 1 {
                    bail!(
                        "la base de datos no puede tener enlaces duros: {}",
                        db.display()
                    );
                }
            }
            Ok(path)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            match fs::symlink_metadata(db) {
                Ok(meta) if meta.file_type().is_symlink() => bail!(
                    "la base de datos es un enlace simbólico colgante: {}",
                    db.display()
                ),
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            let name = db.file_name().ok_or_else(|| {
                anyhow::anyhow!("ruta de base de datos no válida: {}", db.display())
            })?;
            let parent = db
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            fs::create_dir_all(parent)?;
            Ok(fs::canonicalize(parent)?.join(name))
        }
        Err(err) => Err(err.into()),
    }
}

pub(crate) fn open_lock(path: &Path) -> Result<File> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => bail!(
            "el archivo de bloqueo no puede ser un enlace simbólico: {}",
            path.display()
        ),
        Ok(meta) if !meta.is_file() => bail!(
            "el archivo de bloqueo no es un archivo regular: {}",
            path.display()
        ),
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
        options.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        bail!(
            "el archivo de bloqueo no es un archivo regular: {}",
            path.display()
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = file.metadata()?;
        if meta.nlink() != 1 || meta.uid() != rustix::process::geteuid().as_raw() {
            bail!("El archivo de bloqueo debe pertenecer al usuario y no admitir otros enlaces");
        }
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busy(result: Result<DatabaseLease>) {
        let err = result.unwrap_err();
        assert_eq!(
            err.downcast_ref::<ErrorCode>(),
            Some(&ErrorCode::ProfileBusy)
        );
    }

    #[cfg(unix)]
    #[test]
    fn rechaza_enlaces_ambiguos() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("base.sqlite3");
        let alias = dir.path().join("alias");
        symlink(&db, &alias).unwrap();
        assert!(DatabaseLease::cold(&alias).is_err());
        fs::write(&db, b"preservar").unwrap();
        fs::hard_link(&db, dir.path().join("otra")).unwrap();
        assert!(DatabaseLease::host(&db).is_err());
        let other = dir.path().join("otra.sqlite3");
        symlink(&db, lock_path(&other)).unwrap();
        assert!(DatabaseLease::host(&other).is_err());
        assert_eq!(fs::read(&db).unwrap(), b"preservar");
    }

    #[test]
    fn base_ausente() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("a/b/missing.db");
        let lease = DatabaseLease::host(&db).unwrap();
        let parent = fs::canonicalize(db.parent().unwrap()).unwrap();
        assert_eq!(lease.path(), parent.join("missing.db"));
        assert!(!db.exists(), "no debe crearse la base de datos");
        assert!(
            parent.join("missing.db-legion.lock").is_file(),
            "falta el sidecar"
        );
    }

    #[test]
    fn cold_concurrentes() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("cold.db");
        let a = DatabaseLease::cold(&db).unwrap();
        let b = DatabaseLease::cold(&db).unwrap();
        assert_eq!(a.path(), b.path());
    }

    #[test]
    fn conflictos_host() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("host.db");
        let host = DatabaseLease::host(&db).unwrap();
        busy(DatabaseLease::host(&db));
        busy(DatabaseLease::cold(&db));
        drop(host);
        let cold = DatabaseLease::cold(&db).unwrap();
        busy(DatabaseLease::host(&db));
        drop(cold);
    }

    #[test]
    fn liberar() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("release.db");
        drop(DatabaseLease::host(&db).unwrap());
        let cold = DatabaseLease::cold(&db).unwrap();
        drop(cold);
        assert!(
            DatabaseLease::host(&db).is_ok(),
            "el bloqueo debe liberarse"
        );
    }

    #[test]
    fn bases_distintas() {
        let dir = tempfile::tempdir().unwrap();
        let a = DatabaseLease::host(&dir.path().join("a.db")).unwrap();
        let b = DatabaseLease::host(&dir.path().join("b.db")).unwrap();
        assert_ne!(a.path(), b.path());
    }

    #[cfg(unix)]
    #[test]
    fn alias_simbolico() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.db");
        fs::write(&real, b"").unwrap();
        let alias = dir.path().join("alias.db");
        symlink(&real, &alias).unwrap();
        let lease = DatabaseLease::host(&alias).unwrap();
        assert_eq!(lease.path(), fs::canonicalize(&real).unwrap());
        busy(DatabaseLease::cold(&real));
    }
}
