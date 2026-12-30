//! A review identifies content, never authority. The session consumes the
//! independent permission before an execution, even if its review has expired.
use super::*;
use sha2::{Digest, Sha256};

fn trusted(root: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/git");
    cmd.current_dir(root)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PATH", "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-pager",
            "--literal-pathspecs",
            "--git-dir=.git",
            "--work-tree=.",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "gc.auto=0",
            "-c",
            "maintenance.auto=false",
        ]);
    // Respect the user's identity, signing, hooks and credential helper.
    for key in [
        "HOME",
        "XDG_CONFIG_HOME",
        "SSH_AUTH_SOCK",
        "GNUPGHOME",
        "TMPDIR",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd
}

fn target(root: &Path) -> Result<String> {
    let mut cmd = trusted(root);
    cmd.args(["remote", "get-url", "--push", "--all", "origin"]);
    let raw = String::from_utf8(capture(cmd, false)?)?;
    let dest = raw.strip_suffix('\n').ok_or(InvalidRequest)?;
    ensure!(
        !dest.chars().any(char::is_control) && !dest.contains(['?', '#']),
        PermissionDenied
    );
    let secure = dest
        .strip_prefix("https://")
        .is_some_and(|s| !s.contains('@') && !s.is_empty());
    let ssh = dest.starts_with("git@") || dest.starts_with("ssh://git@");
    ensure!(
        secure || ssh || Path::new(dest).is_absolute(),
        PermissionDenied
    );
    ensure!(dest.len() <= 1024, GitLimit);
    Ok(dest.to_owned())
}

fn index_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn plan(dir: &Path, project: Uuid, change: Mutation) -> Result<Review> {
    check_repo(dir)?;
    match dir.join(".git/index.lock").symlink_metadata() {
        Ok(_) => bail!(GitIndexLocked),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let st = status(dir)?;
    let branch = st.branch.ok_or(InvalidTransition)?;
    ensure!(
        !st.changes
            .iter()
            .any(|e| e.worktree == Some(Kind::Conflict)),
        InvalidTransition
    );
    for marker in [
        "MERGE_HEAD",
        "REVERT_HEAD",
        "CHERRY_PICK_HEAD",
        "rebase-apply",
        "rebase-merge",
        "sequencer",
    ] {
        ensure!(!dir.join(".git").join(marker).try_exists()?, TaskConflict);
    }
    let mut review = Review {
        head: st.head,
        branch,
        change,
        target: None,
        paths: Vec::new(),
        confirmation: String::new(),
        index_digest: index_digest(&run(dir, &["ls-files", "--stage", "-z"], false)?),
    };
    let mut hash = Sha256::new();
    hash.update(project.as_bytes());

    match &review.change {
        Mutation::Stage { path } => {
            let kind = st
                .changes
                .iter()
                .filter(|e| &e.path == path)
                .find_map(|e| e.worktree)
                .ok_or(InvalidRequest)?;
            if kind != Kind::Deleted {
                use std::os::unix::fs::MetadataExt;
                let file = legion::local::regular(&dir.join(path)).map_err(|_| PermissionDenied)?;
                let info = file.metadata()?;
                ensure!(info.is_file() && info.nlink() == 1, PermissionDenied);
                hash.update(info.mode().to_le_bytes());
                let mut contents = Sha256::new();
                std::io::copy(&mut &file, &mut contents)?;
                hash.update(contents.finalize());
            } else {
                ensure!(!dir.join(path).try_exists()?, InvalidRequest);
            }
            review.paths.push(path.clone());
        }
        Mutation::Unstage { path } => {
            let item = st
                .changes
                .iter()
                .find(|e| &e.path == path && e.staged.is_some())
                .ok_or(InvalidRequest)?;
            review.paths.push(path.clone());
            if item.staged == Some(Kind::Renamed)
                && let Some(old) = &item.original
            {
                review.paths.push(old.clone());
            }
        }
        Mutation::Commit { message } => {
            ensure!(
                !message.trim().is_empty() && message.len() <= 4096 && !message.contains('\0'),
                InvalidRequest
            );
            review.paths = st
                .changes
                .into_iter()
                .filter(|c| c.staged.is_some())
                .map(|c| c.path)
                .collect();
            ensure!(!review.paths.is_empty(), InvalidTransition);
        }
        Mutation::Publish => {
            ensure!(review.head.is_some(), InvalidTransition);
            review.target = Some(target(dir)?);
        }
    }
    let body = serde_json::to_vec(&review)?;
    ensure!(body.len() < MAX_FRAME - 512, GitLimit);
    hash.update(body);
    review.confirmation = format!("{:x}", hash.finalize());
    Ok(review)
}

fn execute(dir: &Path, r: &Review) -> Result<()> {
    // Let Git and its hooks work on a private copy. A concurrent git add in
    // another client must not expand the commit after the user reviews it.
    let snapshot;
    let mut cmd = trusted(dir);
    match &r.change {
        Mutation::Stage { path } => {
            cmd.args(["add", "-A", "--", path]);
        }
        Mutation::Unstage { .. } => {
            cmd.args(["reset", "--quiet", "--"]).args(&r.paths);
        }
        Mutation::Commit { message } => {
            snapshot = tempfile::Builder::new()
                .prefix("legion-index-")
                .tempdir_in(dir.join(".git"))?;
            let index = snapshot.path().join("index");
            let source = dir.join(".git/index");
            let mut original = legion::local::regular(&source).map_err(|_| PermissionDenied)?;
            let mut private = std::fs::File::create_new(&index)?;
            std::io::copy(&mut original, &mut private)?;
            drop(private);
            let mut verify = trusted(dir);
            verify
                .env("GIT_INDEX_FILE", &index)
                .args(["ls-files", "--stage", "-z"]);
            let checked = capture(verify, false)?;
            ensure!(
                checked == run(dir, &["ls-files", "--stage", "-z"], false)?
                    && index_digest(&checked) == r.index_digest,
                PatchConflict
            );
            cmd.env("GIT_INDEX_FILE", index)
                .args(["commit", "--quiet", "-m", message]);
        }
        Mutation::Publish => {
            let dest = r.target.as_deref().ok_or(InvalidRequest)?;
            let head = r.head.as_deref().ok_or(InvalidRequest)?;
            let protocol = if dest.starts_with('/') {
                "file"
            } else if dest.starts_with("https://") {
                "https"
            } else {
                "ssh"
            };
            cmd.env("GIT_ALLOW_PROTOCOL", protocol).args([
                "-c",
                "remote.origin.mirror=false",
                "-c",
                "push.autoSetupRemote=false",
                "push",
                "--porcelain",
                "--no-follow-tags",
                "--recurse-submodules=no",
                "--",
                "origin",
                &format!("{head}:refs/heads/{}", r.branch),
            ]);
        }
    }
    let child = cmd
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut guard = Guard(Some(child));
    let child = guard.0.as_mut().ok_or(OperationUncertain)?;
    let mut stderr = child.stderr.take().ok_or(OperationUncertain)?;
    // Drain even large hook output. Never forward credentials or arbitrary diagnostics.
    let (sender, errors) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.by_ref().take(16384).read_to_end(&mut bytes);
        let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        let _ = sender.send(bytes);
    });
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if let Some(status) = child.try_wait().map_err(|_| OperationUncertain)? {
            guard.0.take();
            if status.success() {
                return Ok(());
            }
            let bytes = errors
                .recv_timeout(Duration::from_millis(200))
                .unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            // The index may have been locked after the last review.
            if matches!(r.change, Mutation::Stage { .. } | Mutation::Unstage { .. })
                && text
                    .lines()
                    .any(|line| line.contains("index.lock") && line.contains("File exists"))
            {
                bail!(GitIndexLocked);
            }
            if text.contains("signing failed") || text.contains("failed to sign") {
                bail!(GitSigningFailed);
            }
            if text.contains("Author identity unknown") {
                bail!(GitIdentityMissing);
            }
            if matches!(r.change, Mutation::Publish) && !text.contains("failed to push some refs") {
                bail!(OperationUncertain);
            }
            bail!(GitRejected);
        }
        ensure!(Instant::now() < deadline, OperationUncertain);
        thread::sleep(Duration::from_millis(10));
    }
}

impl Workspace {
    pub fn git_change(
        &self,
        root: &Root,
        project: Uuid,
        change: Mutation,
        confirm: Option<String>,
    ) -> Reply {
        let result = (|| -> Result<Reply> {
            let dir = self.authorized_root(root, project)?;
            let _slot = self.workers.worker(project)?;
            let Some(token) = confirm else {
                return Ok(Reply::GitReview {
                    project,
                    review: Box::new(plan(&dir, project, change)?),
                });
            };
            let _write = self.writes.write(project)?;
            let review = plan(&dir, project, change)?;
            ensure!(review.confirmation == token, PatchConflict);
            self.authorized_root(root, project)?;
            execute(&dir, &review)?;
            let head = status(&dir).map_err(|_| OperationUncertain)?.head;
            Ok(Reply::GitChanged { project, head })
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
