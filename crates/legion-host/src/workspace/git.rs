//! Each connection owns at most one bounded Git snapshot.
mod change;
use super::{Workspace, failure, files::Root, worker::Guard};
use anyhow::{Result, bail, ensure};
use legion_protocol::{
    ErrorCode::{self, *},
    MAX_FRAME, Reply,
    git::*,
};
use std::{
    collections::VecDeque,
    io::Read,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

// Never run external LFS processes when inspecting raw working-tree bytes.
const NO_LFS: [&str; 8] = [
    "-c",
    "filter.lfs.clean=",
    "-c",
    "filter.lfs.smudge=",
    "-c",
    "filter.lfs.process=",
    "-c",
    "filter.lfs.required=false",
];
const LIMIT: usize = 2 * 1024 * 1024;

fn run(root: &Path, args: &[&str], no_index: bool) -> Result<Vec<u8>> {
    let mut cmd = Command::new("/usr/bin/git");
    cmd.current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-pager",
            "--literal-pathspecs",
            "--git-dir=.git",
            "--work-tree=.",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.untrackedCache=false",
            "-c",
            "gc.auto=0",
            "-c",
            "maintenance.auto=false",
            "-c",
            "color.ui=false",
        ])
        .args(NO_LFS)
        .args(args);
    capture(cmd, no_index)
}

fn capture(mut cmd: Command, no_index: bool) -> Result<Vec<u8>> {
    let child = cmd
        .process_group(0)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut guard = Guard(Some(child));
    let child = guard.0.as_mut().ok_or(GitUnavailable)?;
    let stdout = child.stdout.take().ok_or(GitUnavailable)?;
    let (tx, rx) = mpsc::sync_channel(1);
    let deadline = Instant::now() + Duration::from_secs(10);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = tx.send(result);
    });
    let bytes = rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| GitLimit)??;
    ensure!(bytes.len() <= LIMIT, GitLimit);
    loop {
        if let Some(status) = child.try_wait()? {
            guard.0.take();
            ensure!(
                status.success() || (no_index && status.code() == Some(1)),
                GitUnavailable
            );
            return Ok(bytes);
        }
        ensure!(Instant::now() < deadline, GitLimit);
        thread::sleep(Duration::from_millis(5));
    }
}

// A linked checkout must point back to this exact root. A gitfile by
// itself is not authority to use another project's index or HEAD.
pub(super) fn metadata_dir(root: &Path) -> Result<std::path::PathBuf> {
    fn pointer(path: &Path, prefix: &str) -> Option<std::path::PathBuf> {
        let mut line = String::new();
        legion::local::regular(path)
            .ok()?
            .take(8193)
            .read_to_string(&mut line)
            .ok()?;
        let value = line
            .strip_suffix('\n')
            .unwrap_or(&line)
            .strip_prefix(prefix)?;
        if line.len() > 8192 || value.is_empty() || value.chars().any(char::is_control) {
            return None;
        }
        let dest = path.parent()?.join(value);
        if dest.symlink_metadata().ok()?.is_symlink() {
            return None;
        }
        dest.canonicalize().ok()
    }
    let marker = root.join(".git");
    let meta = marker.symlink_metadata().map_err(|_| NotRepository)?;
    if meta.is_dir() {
        return Ok(marker);
    }
    ensure!(meta.is_file(), NotRepository);
    let admin = pointer(&marker, "gitdir: ").ok_or(NotRepository)?;
    let parent = admin.parent().ok_or(NotRepository)?;
    ensure!(
        admin.is_dir()
            && parent.ends_with("worktrees")
            && pointer(&admin.join("gitdir"), "").as_deref()
                == Some(marker.canonicalize()?.as_path())
            && pointer(&admin.join("commondir"), "").as_deref() == parent.parent()
            && admin
                .join("HEAD")
                .symlink_metadata()
                .is_ok_and(|m| m.is_file()),
        NotRepository
    );
    Ok(admin)
}

fn check_repo(root: &Path) -> Result<std::path::PathBuf> {
    let admin = metadata_dir(root)?;
    if let Ok(meta) = admin.join("index").symlink_metadata() {
        ensure!(meta.is_file(), PermissionDenied);
    }
    // Even status can invoke a clean filter. Fail closed on local drivers.
    let keys = run(
        root,
        &["config", "--no-includes", "--name-only", "--null", "--list"],
        false,
    )?;
    for key in keys.split(|b| *b == 0) {
        let k = String::from_utf8_lossy(key).to_ascii_lowercase();
        ensure!(
            !k.starts_with("filter.")
                || matches!(
                    key,
                    b"filter.lfs.clean"
                        | b"filter.lfs.smudge"
                        | b"filter.lfs.process"
                        | b"filter.lfs.required"
                ),
            PermissionDenied
        );
        ensure!(
            !k.starts_with("includeif.") && k != "include.path" && k != "core.worktree",
            GitConfigUnsupported
        );
    }
    Ok(admin)
}

struct Status {
    branch: Option<String>,
    head: Option<String>,
    changes: VecDeque<Change>,
}
fn kind(c: u8) -> Result<Option<Kind>> {
    Ok(Some(match c {
        b'.' => return Ok(None),
        b'M' => Kind::Modified,
        b'A' => Kind::Added,
        b'D' => Kind::Deleted,
        b'R' => Kind::Renamed,
        b'C' => Kind::Copied,
        b'T' => Kind::TypeChanged,
        _ => bail!(GitUnavailable),
    }))
}
fn status(root: &Path) -> Result<Status> {
    let out = run(
        root,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--no-ahead-behind",
            "--untracked-files=all",
            "--renames",
            "--ignore-submodules=all",
        ],
        false,
    )?;
    let mut rows = std::str::from_utf8(&out)?.split_terminator('\0');
    let mut state = Status {
        branch: None,
        head: None,
        changes: VecDeque::new(),
    };
    while let Some(row) = rows.next() {
        if let Some(branch) = row.strip_prefix("# branch.head ") {
            if branch != "(detached)" {
                state.branch = Some(branch.to_owned());
            }
            continue;
        }
        if let Some(head) = row.strip_prefix("# branch.oid ") {
            if head != "(initial)" {
                state.head = Some(head.to_owned());
            }
            continue;
        }
        if row.starts_with("# ") {
            continue;
        }
        let (path, original, staged, worktree) = if let Some(path) = row.strip_prefix("? ") {
            (path, None, None, Some(Kind::Untracked))
        } else {
            let tag = row.as_bytes().first().ok_or(GitUnavailable)?;
            let n = match tag {
                b'1' => 9,
                b'2' => 10,
                b'u' => 11,
                _ => bail!(GitUnavailable),
            };
            let path = row.splitn(n, ' ').nth(n - 1).ok_or(GitUnavailable)?;
            let original = if *tag == b'2' {
                Some(rows.next().ok_or(GitUnavailable)?.to_owned())
            } else {
                None
            };
            let (x, y) = if *tag == b'u' {
                (None, Some(Kind::Conflict))
            } else {
                (kind(row.as_bytes()[2])?, kind(row.as_bytes()[3])?)
            };
            (path, original, x, y)
        };
        state.changes.push_back(Change {
            path: path.to_owned(),
            original,
            staged,
            worktree,
        });
    }
    Ok(state)
}

pub(super) fn check_cycle(root: &Path, files: &[String], context: &[String]) -> Result<()> {
    if !root.join(".git").try_exists()? {
        return Ok(());
    }
    check_repo(root)?;
    let paths = files
        .iter()
        .map(|s| {
            s.strip_prefix('+')
                .or_else(|| s.strip_prefix("test:"))
                .unwrap_or(s)
        })
        .chain(context.iter().map(String::as_str));
    let mut args = vec!["check-attr", "-z", "filter", "--"];
    args.extend(paths);
    ensure!(
        args.len() <= 68 && args[4..].iter().all(|p| p.len() <= 512),
        InvalidRequest
    );
    unfiltered(&run(root, &args, false)?)
}
fn unfiltered(output: &[u8]) -> Result<()> {
    let raw = output.strip_suffix(&[0]).ok_or(GitUnavailable)?;
    let mut fields = raw.split(|b| *b == 0);
    while fields.next().is_some() {
        ensure!(
            fields.next() == Some(b"filter".as_slice())
                && matches!(fields.next(), Some(b"unspecified" | b"unset")),
            GitFilteredPath
        );
    }
    Ok(())
}
fn diff(dir: &Path, root: &Root, path: &str, side: Side) -> Result<(String, bool)> {
    let status = status(dir)?;
    let change = status
        .changes
        .iter()
        // An indexed deletion and a new untracked file can share the same name.
        .filter(|c| c.path == path)
        .find_map(|c| {
            match side {
                Side::Staged => c.staged,
                Side::Worktree => c.worktree,
            }
            .map(|kind| (c, kind))
        })
        .ok_or(InvalidRequest)?;
    let (change, kind) = change;
    let mut args = vec![
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--ignore-submodules=all",
        "--no-relative",
    ];
    let new = kind == Kind::Untracked;
    let local;
    if new {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = root.directory(parent)?;
        use rustix::fs::{AtFlags, FileType, statat};
        let m = statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
        ensure!(
            FileType::from_raw_mode(m.st_mode) == FileType::RegularFile && m.st_nlink == 1,
            PermissionDenied
        );
        local = format!("./{path}");
        args.extend(["--no-index", "--", "/dev/null", &local]);
    } else {
        if side == Side::Staged {
            args.push("--cached");
        }
        args.extend(["--find-renames", "--", path]);
        if kind == Kind::Renamed
            && let Some(old) = change.original.as_deref()
        {
            args.push(old);
        }
    }
    unfiltered(&run(
        dir,
        &["check-attr", "-z", "filter", "--", path],
        false,
    )?)?;
    let bytes = run(dir, &args, new)?;
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok((String::new(), true));
    };
    let binary = text.contains('\0')
        || text
            .lines()
            .any(|s| s.starts_with("Binary files ") && s.ends_with(" differ"));
    Ok((if binary { String::new() } else { text }, binary))
}

enum View {
    Status(Status),
    Diff {
        path: String,
        side: Side,
        text: String,
        binary: bool,
    },
}
pub(crate) struct Snapshot {
    project: Uuid,
    revision: String,
    offset: usize,
    view: View,
}
impl Snapshot {
    fn page(&mut self) -> Result<(Reply, bool)> {
        let project = self.project;
        let revision = self.revision.clone();
        let cursor = |offset| Cursor { offset, revision };
        match &mut self.view {
            View::Status(s) => {
                let mut left = (MAX_FRAME - 512)
                    .checked_sub(serde_json::to_vec(&(&s.branch, &s.head))?.len())
                    .ok_or(GitLimit)?;
                let mut changes = Vec::new();
                while let Some(entry) = s.changes.front() {
                    let size = serde_json::to_vec(entry)?.len() + 1;
                    if size > left || changes.len() == 128 {
                        break;
                    }
                    left -= size;
                    changes.push(s.changes.pop_front().ok_or(GitUnavailable)?);
                }
                let more = !s.changes.is_empty();
                ensure!(!more || !changes.is_empty(), GitLimit);
                self.offset += changes.len();
                Ok((
                    Reply::GitStatus {
                        project,
                        branch: s.branch.clone(),
                        head: s.head.clone(),
                        changes,
                        next: more.then(|| cursor(self.offset)),
                    },
                    more,
                ))
            }
            View::Diff {
                side, text, binary, ..
            } => {
                let start = self.offset;
                let mut end = text.floor_char_boundary((start + MAX_FRAME - 512).min(text.len()));
                while serde_json::to_vec(&text[start..end])?.len() > MAX_FRAME - 512 {
                    end = text.floor_char_boundary(start + (end - start) / 2);
                }
                self.offset = end;
                let more = end < text.len();
                Ok((
                    Reply::GitDiff {
                        project,
                        side: *side,
                        binary: *binary,
                        patch: text[start..end].to_owned(),
                        next: more.then(|| cursor(end)),
                    },
                    more,
                ))
            }
        }
    }
}

impl Workspace {
    pub fn git(
        &self,
        root: &Root,
        project: Uuid,
        op: GitOp,
        cache: &mut Option<Snapshot>,
    ) -> Reply {
        let result = (|| -> Result<Reply> {
            let dir = self.authorized_root(root, project)?;
            let cursor = match &op {
                GitOp::Status { cursor } | GitOp::Diff { cursor, .. } => cursor,
            };
            let mut snap = if let Some(c) = cursor {
                let s = cache.take().ok_or(InvalidCursor)?;
                ensure!(
                    s.project == project && c.revision == s.revision && c.offset == s.offset,
                    InvalidCursor
                );
                match (&op, &s.view) {
                    (GitOp::Status { .. }, View::Status(_)) => {}
                    (
                        GitOp::Diff { side, path, .. },
                        View::Diff {
                            side: s, path: p, ..
                        },
                    ) if side == s && path == p => {}
                    _ => bail!(InvalidCursor),
                }
                s
            } else {
                let _slot = self.workers.worker(project)?;
                *cache = None;
                check_repo(&dir)?;
                let view = match op {
                    GitOp::Status { .. } => View::Status(status(&dir)?),
                    GitOp::Diff { path, side, .. } => {
                        let (text, binary) = diff(&dir, root, &path, side)?;
                        View::Diff {
                            path,
                            side,
                            text,
                            binary,
                        }
                    }
                };
                Snapshot {
                    project,
                    revision: Uuid::new_v4().to_string(),
                    offset: 0,
                    view,
                }
            };
            let (reply, more) = snap.page()?;
            if more {
                *cache = Some(snap);
            }
            Ok(reply)
        })();
        result.unwrap_or_else(|e| {
            if e.is::<ErrorCode>() {
                failure(e)
            } else {
                Reply::error(GitUnavailable)
            }
        })
    }
}
