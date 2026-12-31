//! A ticket pins a directory descriptor. Never resolve a client path against cwd.
use super::{Workspace, failure};
use anyhow::{Result, ensure};
use legion_protocol::{
    ErrorCode::{self, *},
    MAX_FRAME, Reply,
    files::{Entry, FileOp, MAX_DOCUMENT},
};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub(crate) struct Root {
    path: PathBuf,
    dir: File,
}
fn flags() -> OFlags {
    OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK
}
pub(super) fn valid(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.eq_ignore_ascii_case(".git")
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}
fn same(a: &File, b: &File) -> Result<bool> {
    let (a, b) = (a.metadata()?, b.metadata()?);
    Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
}
impl Root {
    pub fn open(path: &Path, profile: &Path, db: &Path) -> Result<Self> {
        let path = path.canonicalize()?;
        let profile = profile.canonicalize()?;
        ensure!(
            !profile.starts_with(&path) && !db.starts_with(&path),
            "Mantén el perfil y la base de Legion fuera del proyecto"
        );
        let dir = fs::open(&path, flags() | OFlags::DIRECTORY, Mode::empty())?.into();
        Ok(Self { path, dir })
    }
    pub(super) fn directory(&self, path: &str) -> Result<File> {
        let mut dir = self.dir.try_clone()?;
        if !path.is_empty() {
            for name in path.split('/') {
                ensure!(valid(name), InvalidRequest);
                dir = fs::openat(&dir, name, flags() | OFlags::DIRECTORY, Mode::empty())?.into();
            }
        }
        Ok(dir)
    }
}

impl Workspace {
    pub(crate) fn authorized_root(&self, root: &Root, project: Uuid) -> Result<PathBuf> {
        let path = self
            .with_store(|store| {
                ensure!(store.select_project(project)?, UnknownProject);
                store.cycle_root()
            })
            .map_err(|e| {
                if e.is::<legion::ProjectIdentityConflict>() {
                    PermissionDenied.into()
                } else {
                    e
                }
            })?;
        ensure!(
            path == root.path
                && same(
                    &root.dir,
                    &File::from(fs::open(&path, flags() | OFlags::DIRECTORY, Mode::empty())?)
                )?,
            PermissionDenied
        );
        Ok(path)
    }

    pub fn files(&self, root: &Root, project: Uuid, op: FileOp, write: bool) -> Reply {
        let result = (|| -> Result<Reply> {
            if matches!(op, FileOp::Save { .. }) {
                ensure!(write, PermissionDenied);
            }
            self.authorized_root(root, project)?;
            match op {
                FileOp::List { path, after } => list(project, &root.directory(&path)?, after),
                FileOp::Read { path } => document(root, project, &path, None),
                FileOp::Save {
                    path,
                    text,
                    revision,
                } => {
                    // Serialize competing saves, without holding the SQLite mutex.
                    let _guard = self.writes.write(project)?;
                    document(root, project, &path, Some((text, revision)))
                }
            }
        })();
        result.unwrap_or_else(|e| {
            if e.is::<ErrorCode>() {
                failure(e)
            } else {
                Reply::error(InvalidRequest)
            }
        })
    }
}

fn list(project: Uuid, dir: &File, after: Option<String>) -> Result<Reply> {
    ensure!(after.as_deref().is_none_or(valid), InvalidCursor);
    // Keep only the nearest page even for large build directories.
    let mut page = BTreeMap::new();
    let mut more = false;
    for entry in Dir::read_from(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        if !valid(name) || after.as_deref().is_some_and(|s| name <= s) {
            continue;
        }
        let Ok(stat) = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
            continue;
        };
        let directory = match FileType::from_raw_mode(stat.st_mode) {
            FileType::Directory => true,
            FileType::RegularFile if stat.st_nlink == 1 => false,
            _ => continue,
        };
        page.insert(name.to_owned(), directory);
        if page.len() > 64 {
            page.pop_last();
            more = true;
        }
    }
    let mut bytes = 512;
    let mut entries = Vec::new();
    for (name, directory) in page {
        let entry = Entry { name, directory };
        bytes += serde_json::to_vec(&entry)?.len() + 1;
        if bytes > MAX_FRAME {
            ensure!(!entries.is_empty(), InvalidRequest);
            more = true;
            break;
        }
        entries.push(entry);
    }
    Ok(Reply::Directory {
        project,
        entries,
        more,
    })
}

fn revision(project: Uuid, path: &str, text: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(project.as_bytes());
    hash.update(path);
    hash.update([0]);
    hash.update(text);
    format!("{:x}", hash.finalize())
}
fn load(dir: &File, name: &str, write: bool) -> Result<(File, String)> {
    let stat = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    ensure!(
        FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile,
        InvalidRequest
    );
    let access = if write { OFlags::RDWR } else { OFlags::RDONLY };
    let file: File = fs::openat(dir, name, flags() | access, Mode::empty())?.into();
    let m = file.metadata()?;
    ensure!(m.is_file() && m.nlink() == 1, PermissionDenied);
    if write {
        ensure!(
            m.mode() & 0o222 != 0 && m.mode() & 0o7000 == 0,
            PermissionDenied
        );
    }
    let mut text = String::new();
    (&file)
        .take(MAX_DOCUMENT as u64 + 1)
        .read_to_string(&mut text)?;
    check_text(&text)?;
    Ok((file, text))
}
fn check_text(text: &str) -> Result<()> {
    ensure!(
        !text.contains('\0') && text.len() <= MAX_DOCUMENT,
        InvalidRequest
    );
    Ok(())
}
pub(super) fn document(
    root: &Root,
    project: Uuid,
    path: &str,
    save: Option<(String, String)>,
) -> Result<Reply> {
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    ensure!(
        !path.starts_with('/') && !parent.ends_with('/') && valid(name),
        InvalidRequest
    );
    let dir = root.directory(parent)?;
    let (original, text) = load(&dir, name, save.is_some())?;
    let base = revision(project, path, &text);
    let Some((new, expected)) = save else {
        return Ok(Reply::Document {
            project,
            text,
            revision: base,
        });
    };
    ensure!(base == expected, PatchConflict);
    check_text(&new)?;
    let tmp = format!(".legion-{}", Uuid::new_v4());
    let mut out: File = fs::openat(
        &dir,
        tmp.as_str(),
        flags() | OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY,
        Mode::RUSR | Mode::WUSR,
    )?
    .into();
    let result = (|| -> Result<()> {
        out.write_all(new.as_bytes())?;
        let mode = original.metadata()?.mode() & 0o777;
        fs::fchmod(&out, Mode::from_bits_truncate(mode as _))?;
        out.sync_all()?;
        let (current, latest) = load(&dir, name, true)?;
        ensure!(
            same(&dir, &root.directory(parent)?)?
                && same(&original, &current)?
                && latest == text
                && current.metadata()?.mode() & 0o777 == mode,
            PatchConflict
        );
        let staged: File =
            fs::openat(&dir, tmp.as_str(), flags() | OFlags::RDONLY, Mode::empty())?.into();
        ensure!(
            same(&out, &staged)? && staged.metadata()?.nlink() == 1,
            PatchConflict
        );
        fs::renameat(&dir, tmp.as_str(), &dir, name)?;
        dir.sync_all().map_err(|_| OperationUncertain)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::unlinkat(&dir, tmp.as_str(), AtFlags::empty());
    }
    result?;
    Ok(Reply::FileSaved {
        project,
        revision: revision(project, path, &new),
    })
}
