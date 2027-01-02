use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

pub(super) fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
fn setup() -> (Host, Client, Value, std::path::PathBuf) {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let root = dir.path().join("repo");
    fs::create_dir(&root).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(dir.path())
        .arg("--issue-git")
        .arg(&root)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut buf = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut buf)
        .unwrap();
    let h = Host {
        dir,
        child,
        ticket: buf.trim().parse().unwrap(),
    };
    let mut c = h.raw();
    let ready=c.call(json!({"op":"negotiate","requested":{"engine":["workspace","git","file_write","files"],"permissions":{"commit":true,"publish":true}},"proof":h.ticket}));
    assert_eq!(ready["granted"]["engine"], json!(["git", "workspace"]));
    assert_eq!(ready["granted"]["permissions"]["commit"], false);
    assert_eq!(ready["granted"]["permissions"]["publish"], false);
    let p = c.call(json!({"op":"project_open","root":root}))["project"].clone();
    assert!(p.is_string());
    (h, c, p, root)
}
fn op(p: &Value, operation: Value) -> Value {
    json!({"op":"git","project":p,"operation":operation})
}
pub(super) fn status(p: &Value) -> Value {
    op(p, json!({"action":"status"}))
}
pub(super) fn diff(p: &Value, path: &str, side: &str) -> Value {
    op(p, json!({"action":"diff","path":path,"side":side}))
}

#[test]
#[ignore = "Git local y sockets Unix"]
fn git_separates_index_worktree_and_rename_without_writes() {
    let (_h, mut c, p, root) = setup();
    git(&root, &["init", "-b", "main"]);
    let name = "a file 🐐";
    fs::write(root.join(name), "base\n").unwrap();
    fs::write(root.join("old"), "rename\n").unwrap();
    fs::write(root.join("delete"), "gone\n").unwrap();
    git(&root, &["add", "."]);
    let first = c.call(status(&p));
    assert_eq!(first["branch"], "main", "{first}");
    assert!(first["head"].is_null());
    assert_eq!(c.call(diff(&p, name, "staged"))["type"], "git_diff");
    git(&root, &["commit", "-m", "fixture"]);
    git(&root, &["mv", "old", "new"]);
    fs::remove_file(root.join("delete")).unwrap();
    fs::write(root.join(name), "staged\n").unwrap();
    git(&root, &["add", name]);
    fs::write(root.join(name), "local\n").unwrap();
    let index = fs::read(root.join(".git/index")).unwrap();
    let s = c.call(status(&p));
    assert!(s["head"].is_string(), "{s}");
    let find = |n: &str| {
        s["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["path"] == n)
            .unwrap()
    };
    assert_eq!(find(name)["staged"], "modified");
    assert_eq!(find(name)["worktree"], "modified");
    assert_eq!(find("new")["original"], "old");
    assert_eq!(find("delete")["worktree"], "deleted");
    for (file, side, fragment) in [
        (name, "staged", "-base\n+staged"),
        (name, "worktree", "-staged\n+local"),
        ("new", "staged", "rename from old"),
        ("delete", "worktree", "-gone"),
    ] {
        let d = c.call(diff(&p, file, side));
        assert!(
            d["patch"].as_str().is_some_and(|s| s.contains(fragment)),
            "{d}"
        );
    }
    assert_eq!(index, fs::read(root.join(".git/index")).unwrap());
    assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "local\n");
    git(&root, &["checkout", "--detach", "HEAD"]);
    let detached = c.call(status(&p));
    assert!(detached["branch"].is_null() && detached["head"].is_string());
}

#[test]
#[ignore = "Git local y sockets Unix"]
fn git_restricts_capabilities_paths_and_drivers() {
    let (h, mut c, p, root) = setup();
    assert_eq!(h.connect().call(status(&p))["code"], "permission_denied");
    assert_eq!(c.call(status(&p))["code"], "not_repository");
    let other = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    assert_eq!(c.call(status(&other))["code"], "permission_denied");
    git(&root, &["init"]);
    assert_eq!(
        c.call(diff(&p, "../outside", "worktree"))["code"],
        "invalid_request"
    );
    fs::write(root.join("bin"), [0, 1, 2]).unwrap();
    let d = c.call(diff(&p, "bin", "worktree"));
    assert_eq!(d["binary"], true, "{d}");
    assert_eq!(d["patch"], "");
    fs::write(root.join(".gitattributes"), "* filter=local\n").unwrap();
    git(&root, &["config", "filter.local.clean", "touch marker"]);
    assert_eq!(c.call(status(&p))["code"], "permission_denied");
    assert!(!root.join("marker").exists());
}

#[test]
#[ignore = "Git local y sockets Unix"]
fn lfs_status_never_runs_filters_and_unrelated_diffs_still_work() {
    let (_h, mut c, p, root) = setup();
    git(&root, &["init", "-b", "main"]);
    fs::write(root.join("asset.bin"),"version https://git-lfs.github.com/spec/v1\noid sha256:0000000000000000000000000000000000000000000000000000000000000000\nsize 4\n").unwrap();
    git(&root, &["add", "asset.bin"]);
    fs::write(
        root.join(".gitattributes"),
        "*.bin filter=lfs diff=lfs -text\n",
    )
    .unwrap();
    fs::write(root.join("asset.bin"), "real").unwrap();
    fs::write(root.join("source.js"), "ok").unwrap();
    for key in ["filter.lfs.clean", "filter.lfs.process"] {
        git(&root, &["config", key, "touch marker"]);
    }
    git(&root, &["config", "filter.lfs.required", "true"]);
    let view = c.call(status(&p));
    assert_eq!(view["branch"], "main", "{view}");
    assert_eq!(
        c.call(diff(&p, "source.js", "worktree"))["type"],
        "git_diff"
    );
    assert_eq!(
        c.call(diff(&p, "asset.bin", "worktree"))["code"],
        "git_filtered_path"
    );
    assert!(!root.join("marker").exists());
    git(&root, &["config", "filter.lfs.other.clean", "cat"]);
    assert_eq!(c.call(status(&p))["code"], "permission_denied");
    git(&root, &["config", "--unset", "filter.lfs.other.clean"]);
    git(&root, &["config", "includeIf.gitdir:/tmp/.path", "missing"]);
    assert_eq!(c.call(status(&p))["code"], "git_config_unsupported");
}

#[test]
#[ignore = "Git local y sockets Unix"]
fn git_pages_are_stable_across_external_changes() {
    let (_h, mut c, p, root) = setup();
    git(&root, &["init"]);
    for i in 0..140 {
        fs::write(root.join(format!("demo{i}")), "test").unwrap();
    }
    let mut page = c.call(status(&p));
    assert!(page["next"].is_object(), "{page}");
    fs::write(root.join("zzz"), "later").unwrap();
    let mut count = 0;
    loop {
        count += page["changes"].as_array().unwrap().len();
        if page["next"].is_null() {
            break;
        }
        page = c.call(op(&p, json!({"action":"status","cursor":page["next"]})));
    }
    assert_eq!(count, 140);
    let name = ":(glob)*";
    let content = "🐐".repeat(9000);
    fs::write(root.join(name), &content).unwrap();
    let mut command = diff(&p, name, "worktree");
    let mut patch = String::new();
    loop {
        let page = c.call(command.clone());
        assert_eq!(page["type"], "git_diff", "{page}");
        patch.push_str(page["patch"].as_str().unwrap());
        if page["next"].is_null() {
            break;
        }
        fs::write(root.join(name), "new").unwrap();
        command["operation"]["cursor"] = page["next"].clone();
    }
    assert!(patch.contains(&content));
    assert_eq!(c.call(command)["code"], "invalid_cursor");
}

#[test]
#[ignore = "Git local y sockets Unix"]
fn git_distinguishes_removed_and_recreated_path_and_disables_external_diff() {
    let (_h, mut c, p, root) = setup();
    git(&root, &["init", "-b", "main"]);
    fs::write(root.join("same"), "tracked\n").unwrap();
    git(&root, &["add", "same"]);
    git(&root, &["commit", "-m", "fixture"]);
    git(&root, &["rm", "--cached", "same"]);
    fs::write(root.join("same"), "fresh\n").unwrap();
    git(&root, &["config", "diff.external", "touch marker"]);
    for (side, fragment) in [("staged", "-tracked"), ("worktree", "+fresh")] {
        let d = c.call(diff(&p, "same", side));
        assert!(
            d["patch"].as_str().is_some_and(|s| s.contains(fragment)),
            "{d}"
        );
    }
    assert!(!root.join("marker").exists());
    fs::write(root.join("-"), "literal\n").unwrap();
    let d = c.call(diff(&p, "-", "worktree"));
    assert!(
        d["patch"].as_str().is_some_and(|s| s.contains("+literal")),
        "{d}"
    );
}
mod writes;
