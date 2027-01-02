use super::*;
use std::path::PathBuf;
struct Repo {
    host: Host,
    root: PathBuf,
    id: Value,
    read: Client,
    stage: Client,
    unstage: Client,
    commit: Client,
    publish: Client,
}
fn setup_write() -> Repo {
    setup_checkout(false)
}
fn setup_checkout(linked: bool) -> Repo {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let root = dir.path().join("repo");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-b", "main"]);
    git(&root, &["config", "user.name", "Test"]);
    git(&root, &["config", "user.email", "test@example.invalid"]);
    git(dir.path(), &["init", "--bare", "remote.git"]);
    git(
        &root,
        &[
            "remote",
            "add",
            "origin",
            dir.path().join("remote.git").to_str().unwrap(),
        ],
    );
    let root = if linked {
        git(&root, &["commit", "--allow-empty", "-m", "base"]);
        let work = dir.path().join("linked checkout");
        git(
            &root,
            &["worktree", "add", "-b", "feature", work.to_str().unwrap()],
        );
        work
    } else {
        root
    };
    fs::write(root.join("a file"), "first\n").unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_legion-host"));
    cmd.arg("--profile")
        .arg(dir.path())
        .env("HOME", dir.path())
        .env_remove("XDG_CONFIG_HOME");
    for flag in [
        "--issue-git",
        "--issue-stage",
        "--issue-unstage",
        "--issue-commit",
        "--issue-publish",
    ] {
        cmd.arg(flag).arg(&root);
    }
    let mut child = cmd.stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let host = Host {
        dir,
        child,
        ticket: Uuid::nil(),
    };
    let mut client = || {
        let proof = lines.next().unwrap().unwrap();
        let mut c = host.raw();
        let reply=c.call(json!({"op":"negotiate","requested":{"engine":["workspace","git","git_stage","git_unstage"],"permissions":{"commit":true,"publish":true,"apply":true}},"proof":proof}));
        assert_eq!(reply["type"], "ready");
        assert_eq!(reply["granted"]["permissions"]["apply"], false);
        c
    };
    let mut read = client();
    let id = read.call(json!({"op":"project_open","root":root}))["project"].clone();
    Repo {
        stage: client(),
        unstage: client(),
        commit: client(),
        publish: client(),
        read,
        id,
        root,
        host,
    }
}
fn change(p: &Value, action: &str) -> Value {
    let mut change = json!({"action":action});
    match action {
        "stage" | "unstage" => change["path"] = json!("a file"),
        "commit" => change["message"] = json!("only reviewed index"),
        _ => {}
    }
    json!({"op":"git_change","project":p,"change":change})
}
fn reviewed(r: &mut Repo, action: &str) -> Value {
    let mut cmd = change(&r.id, action);
    let response = r.read.call(cmd.clone());
    assert_eq!(response["type"], "git_review", "{response}");
    cmd["confirm"] = response["review"]["confirmation"].clone();
    assert!(cmd["confirm"].is_string());
    cmd
}
fn ok(c: &mut Client, cmd: Value) -> Value {
    let reply = c.call(cmd.clone());
    assert_eq!(reply["type"], "git_changed", "{cmd} {reply}");
    assert_eq!(c.call(cmd)["code"], "permission_denied");
    reply
}
#[test]
#[ignore = "Repositorios Git y sockets temporales"]
fn independent_grants_commit_only_index_and_push_one_branch() {
    let mut r = setup_write();
    let cmd = reviewed(&mut r, "stage");
    for c in [&mut r.read, &mut r.unstage, &mut r.commit, &mut r.publish] {
        assert_eq!(c.call(cmd.clone())["code"], "permission_denied");
    }
    ok(&mut r.stage, cmd);
    let cmd = reviewed(&mut r, "commit");
    assert_eq!(r.publish.call(cmd.clone())["code"], "permission_denied");
    fs::write(r.root.join("a file"), "not staged").unwrap();
    fs::write(r.root.join("b"), "untracked").unwrap();
    let result = ok(&mut r.commit, cmd);
    let head = result["head"].as_str().unwrap();
    let remote = r.host.dir.path().join("remote.git");
    assert!(!remote.join("refs/heads/main").exists());
    git(&r.root, &["tag", "local-only"]);
    let cmd = reviewed(&mut r, "publish");
    assert_eq!(r.unstage.call(cmd.clone())["code"], "permission_denied");
    ok(&mut r.publish, cmd);
    assert_eq!(
        fs::read_to_string(remote.join("refs/heads/main"))
            .unwrap()
            .trim(),
        head
    );
    assert!(!remote.join("refs/tags/local-only").exists());
    let output = Command::new("git")
        .current_dir(remote)
        .args(["show", "main:a file"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"first\n");
    assert_eq!(
        fs::read_to_string(r.root.join("a file")).unwrap(),
        "not staged"
    );
}
#[test]
#[ignore = "Repositorios Git y sockets temporales"]
fn unstage_before_first_commit_leaves_worktree_untouched() {
    let mut r = setup_write();
    let cmd = reviewed(&mut r, "stage");
    ok(&mut r.stage, cmd);
    let cmd = reviewed(&mut r, "unstage");
    fs::write(r.root.join("a file"), "local").unwrap();
    ok(&mut r.unstage, cmd);
    let s = r.read.call(status(&r.id));
    assert_eq!(s["changes"][0]["worktree"], "untracked", "{s}");
    assert_eq!(fs::read_to_string(r.root.join("a file")).unwrap(), "local");
}
#[test]
#[ignore = "Repositorios Git y sockets temporales"]
fn stale_worktree_index_and_destination_are_refused() {
    let mut r = setup_write();
    let cmd = reviewed(&mut r, "stage");
    fs::write(r.root.join("a file"), "external").unwrap();
    assert_eq!(r.stage.call(cmd)["code"], "patch_conflict");
    git(&r.root, &["add", "."]);
    let cmd = reviewed(&mut r, "commit");
    fs::write(r.root.join("b"), "late").unwrap();
    git(&r.root, &["add", "b"]);
    assert_eq!(r.commit.call(cmd)["code"], "patch_conflict");
    assert!(!r.root.join(".git/refs/heads/main").exists());
    git(&r.root, &["commit", "-m", "fixture"]);
    let cmd = reviewed(&mut r, "publish");
    let other = r.host.dir.path().join("other.git");
    git(r.host.dir.path(), &["init", "--bare", "other.git"]);
    git(
        &r.root,
        &["remote", "set-url", "origin", other.to_str().unwrap()],
    );
    assert_eq!(r.publish.call(cmd)["code"], "patch_conflict");
    assert!(!other.join("refs/heads/main").exists());
}
#[test]
#[ignore = "Repositorios Git y sockets temporales"]
fn commit_respects_hooks_and_never_retries() {
    let mut r = setup_write();
    git(&r.root, &["add", "."]);
    let hook = r.root.join(".git/hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\necho called >> calls\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o700)).unwrap();
    let cmd = reviewed(&mut r, "commit");
    assert_eq!(r.commit.call(cmd.clone())["code"], "git_rejected");
    assert_eq!(r.commit.call(cmd)["code"], "permission_denied");
    assert_eq!(
        fs::read_to_string(r.root.join("calls")).unwrap(),
        "called\n"
    );
    assert!(!r.root.join(".git/refs/heads/main").exists());
}

#[test]
#[ignore = "Repositorios Git y sockets temporales"]
fn never_force_push_over_an_independent_remote_commit() {
    let mut r = setup_write();
    git(&r.root, &["add", "."]);
    git(&r.root, &["commit", "-m", "local"]);
    let cmd = reviewed(&mut r, "publish");
    let other = r.host.dir.path().join("peer");
    fs::create_dir(&other).unwrap();
    git(&other, &["init", "-b", "main"]);
    git(&other, &["commit", "--allow-empty", "-m", "independent"]);
    git(&other, &["push", "../remote.git", "main"]);
    let branch = r.host.dir.path().join("remote.git/refs/heads/main");
    let before = fs::read(&branch).unwrap();
    let rejected = r.publish.call(cmd);
    assert_eq!(rejected["code"], "git_rejected", "{rejected}");
    assert_eq!(fs::read(branch).unwrap(), before);
}

#[test]
#[ignore = "Repositorios Git y sockets temporales"]
fn branch_message_and_project_are_bound_to_the_review() {
    let mut r = setup_write();
    git(&r.root, &["add", "."]);
    let mut cmd = reviewed(&mut r, "commit");
    let foreign = r
        .read
        .call(json!({"op":"project_open","root":r.host.dir.path()}))["project"]
        .clone();
    assert_eq!(
        r.read.call(change(&foreign, "commit"))["code"],
        "permission_denied"
    );
    git(&r.root, &["symbolic-ref", "HEAD", "refs/heads/another"]);
    assert_ne!(reviewed(&mut r, "commit")["confirm"], cmd["confirm"]);
    git(&r.root, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    cmd["change"]["message"] = json!("different message");
    assert_eq!(r.commit.call(cmd)["code"], "patch_conflict");
    assert!(!r.root.join(".git/refs/heads/main").exists());
}

#[test]
#[ignore = "Temporary repositories, real Git and Unix sockets"]
fn confirmation_preserves_git_failures_and_never_removes_locks() {
    for (marker, code) in [
        ("index.lock", "git_index_locked"),
        ("MERGE_HEAD", "task_conflict"),
    ] {
        let mut r = setup_write();
        let cmd = reviewed(&mut r, "stage");
        let path = r.root.join(".git").join(marker);
        fs::write(&path, "busy").unwrap();
        assert_eq!(r.read.call(change(&r.id, "stage"))["code"], code);
        assert_eq!(r.stage.call(cmd.clone())["code"], code);
        assert_eq!(r.stage.call(cmd)["code"], "permission_denied");
        assert_eq!(fs::read_to_string(path).unwrap(), "busy");
        assert!(!r.root.join(".git/index").exists());
    }
}

#[test]
#[ignore = "Git worktrees and local sockets"]
fn linked_worktree_has_its_own_index_and_commit() {
    let mut r = setup_checkout(true);
    let main = r.host.dir.path().join("repo");
    fs::write(main.join("main-only"), "private").unwrap();
    git(&main, &["add", "main-only"]);
    let index = fs::read(main.join(".git/index")).unwrap();
    let head = fs::read(main.join(".git/refs/heads/main")).unwrap();
    assert_eq!(r.read.call(status(&r.id))["branch"], "feature");
    let cmd = reviewed(&mut r, "stage");
    ok(&mut r.stage, cmd);
    let cmd = reviewed(&mut r, "commit");
    let reply = ok(&mut r.commit, cmd);
    assert_eq!(
        fs::read_to_string(main.join(".git/refs/heads/feature"))
            .unwrap()
            .trim(),
        reply["head"].as_str().unwrap()
    );
    assert_eq!(index, fs::read(main.join(".git/index")).unwrap());
    assert_eq!(head, fs::read(main.join(".git/refs/heads/main")).unwrap());
    fs::write(
        r.root.join(".git"),
        format!("gitdir: {}\n", main.join(".git").display()),
    )
    .unwrap();
    assert_eq!(r.read.call(status(&r.id))["code"], "not_repository");
}

#[test]
#[ignore = "Git local y sockets Unix"]
fn lfs_stage_requires_native_git() {
    let mut r = setup_write();
    fs::write(r.root.join(".gitattributes"), "* filter=lfs\n").unwrap();
    git(&r.root, &["config", "filter.lfs.clean", "touch marker"]);
    let reply = r.read.call(change(&r.id, "stage"));
    assert_eq!(reply["code"], "git_filtered_path", "{reply}");
    assert!(!r.root.join("marker").exists());
}
