use super::Store;
use anyhow::{Context, Result, ensure};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct Writer {
    file: File,
    path: PathBuf,
}

impl Writer {
    fn acquire(path: PathBuf, create: bool) -> Result<Option<Self>> {
        let mut options = OpenOptions::new();
        options
            .create(create)
            .truncate(false)
            .read(true)
            .write(true);
        #[cfg(unix)]
        {
            use rustix::fs::OFlags;
            use std::os::unix::fs::OpenOptionsExt;
            options
                .mode(0o600)
                .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32);
        }
        let file = options.open(&path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        let guard = Self { file, path };
        // A previous owner may have unlinked the file between open and lock.
        // Never allow a writer to proceed on a detached inode.
        ensure!(guard.current()?, "Bloqueo de chat obsoleto o inválido");
        Ok(Some(guard))
    }

    fn current(&self) -> Result<bool> {
        let meta = self.file.metadata()?;
        if !meta.is_file() || meta.len() != 0 {
            return Ok(false);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let name = self.path.symlink_metadata()?;
            Ok(meta.nlink() == 1
                && meta.uid() == rustix::process::geteuid().as_raw()
                && meta.dev() == name.dev()
                && meta.ino() == name.ino())
        }
        #[cfg(not(unix))]
        Ok(true)
    }
}

#[cfg(unix)]
impl Drop for Writer {
    fn drop(&mut self) {
        // Remove the name while still owning the lock. Other openers check current().
        if self.current().unwrap_or(false) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl Store {
    fn chat_folder(&self, create: bool) -> Result<PathBuf> {
        let mut path = Path::new(self.db.path().context("Base sin ruta")?)
            .parent()
            .context("Sin directorio")?
            .to_owned();
        for part in [".legion", "chat"] {
            path.push(part);
            if create {
                std::fs::create_dir_all(&path)?;
            }
            ensure!(
                path.symlink_metadata()?.is_dir(),
                "Directorio de chat inválido"
            );
        }
        Ok(path)
    }

    pub(super) fn chat_lock(
        &self,
        project: &str,
        id: Uuid,
        create: bool,
    ) -> Result<Option<Writer>> {
        let project = project.parse::<Uuid>()?;
        Writer::acquire(
            self.chat_folder(create)?
                .join(format!("{project}-{id}.lock")),
            create,
        )
    }

    // Best-effort cleanup of files left by older builds or a crashed process.
    #[cfg(unix)]
    pub(super) fn prune_chat_locks(&self) -> Result<()> {
        let mut known = self.db.prepare("SELECT 1 FROM projects WHERE id=?")?;
        for entry in std::fs::read_dir(self.chat_folder(false)?)?.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str().and_then(|n| n.strip_suffix(".lock")) else {
                continue;
            };
            let Some((project, thread)) = name.split_at_checked(36) else {
                continue;
            };
            if project.parse::<Uuid>().is_err()
                || thread
                    .strip_prefix('-')
                    .and_then(|s| s.parse::<Uuid>().ok())
                    .is_none()
                || !known.exists([project])?
            {
                continue;
            }
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                let _ = Writer::acquire(entry.path(), false);
            }
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
#[test]
fn locks_are_bounded_and_recovery_respects_a_live_writer() -> Result<()> {
    use super::Body;
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("chat.sqlite3");
    let mut store = Store::open(&db, dir.path())?;
    let mut other = Store::open(&db, dir.path())?;
    for _ in 0..12 {
        let id = store.new_thread("demo".into(), None)?;
        let _writer = store.writer(id)?.unwrap();
        store.chat_append(id, &Body::Archive)?;
        store.delete_thread(id)?;
    }
    let folder = store.chat_folder(false)?;
    assert_eq!(std::fs::read_dir(&folder)?.count(), 0);
    let id = store.new_thread("activo".into(), None)?;
    let writer = store.writer(id)?.unwrap();
    store.chat_append(id, &super::tests::user(Uuid::new_v4()))?;
    let stale = folder.join(format!("{}-{}.lock", store.project, Uuid::new_v4()));
    File::create(&stale)?;
    let unrelated = folder.join(format!("{}-{}.lock", Uuid::new_v4(), Uuid::new_v4()));
    File::create(&unrelated)?;
    let data = folder.join(format!("{}-{}.lock", store.project, Uuid::new_v4()));
    std::fs::write(&data, "conservar")?;
    assert_eq!(other.recover_chats()?, 0);
    assert!(other.responding(id)?);
    assert!(!stale.exists() && unrelated.exists() && data.exists());
    assert!(writer.current()?);
    assert!(other.writer(id)?.is_none());
    drop(writer);
    assert_eq!(other.recover_chats()?, 1);
    assert!(!other.responding(id)?);
    assert!(other.writer(id)?.is_some());
    Ok(())
}
