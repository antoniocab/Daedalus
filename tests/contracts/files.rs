use super::*;
use std::fs;

fn setup() -> (Host, Client, Value, Client, Value) {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    for root in [&a, &b] {
        fs::create_dir(root).unwrap();
        fs::write(root.join("README"), "initial").unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(dir.path())
        .arg("--issue-files")
        .arg(&b)
        .arg("--issue-edit")
        .arg(&a)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ticket = lines.next().unwrap().unwrap().parse().unwrap();
    let h = Host { dir, child, ticket };
    let connect = |root: &Path, proof: String| {
        let mut c = h.raw();
        let reply=c.call(json!({"op":"negotiate","requested":{"engine":["workspace","files","file_write"]},"proof":proof}));
        assert_eq!(reply["type"], "ready");
        let project = c.call(json!({"op":"project_open","root":root}))["project"].clone();
        assert!(project.is_string());
        (c, project)
    };
    let (b, pb) = connect(&b, ticket.to_string());
    let (a, pa) = connect(&a, lines.next().unwrap().unwrap());
    (h, a, pa, b, pb)
}
fn op(project: &Value, operation: Value) -> Value {
    json!({"op":"files","project":project,"operation":operation})
}
pub(super) fn read(project: &Value, path: &str) -> Value {
    op(project, json!({"action":"read","path":path}))
}
pub(super) fn save(project: &Value, revision: &Value) -> Value {
    op(
        project,
        json!({"action":"save","path":"README","revision":revision,"text":"edited"}),
    )
}

#[test]
#[ignore = "Requiere sockets Unix y procesos locales"]
fn files_are_scoped_and_save_preserves_the_index() {
    let (h, mut a, pa, mut b, pb) = setup();
    let root = h.dir.path().join("a");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        out.stdout
    };
    git(&["init", "-q"]);
    git(&["add", "README"]);
    assert_eq!(
        h.connect().call(read(&pa, "README"))["code"],
        "permission_denied"
    );
    assert_eq!(
        h.raw()
            .call(json!({"op":"negotiate","requested":{"engine":["files"]},"proof":h.ticket}))["code"],
        "permission_denied"
    );
    assert_eq!(a.call(read(&pb, "README"))["code"], "permission_denied");
    let ra = a.call(read(&pa, "README"))["revision"].clone();
    let rb = b.call(read(&pb, "README"))["revision"].clone();
    assert_ne!(ra, rb);
    assert_eq!(b.call(save(&pb, &rb))["code"], "permission_denied");
    assert_eq!(a.call(save(&pa, &rb))["code"], "patch_conflict");
    fs::write(root.join("README"), "external").unwrap();
    assert_eq!(a.call(save(&pa, &ra))["code"], "patch_conflict");
    let latest = a.call(read(&pa, "README"));
    assert_eq!(latest["text"], "external");
    let saved = a.call(save(&pa, &latest["revision"]));
    assert_eq!(saved["type"], "file_saved", "{saved}");
    assert_eq!(git(&["show", ":README"]), b"initial");
    assert_eq!(a.call(read(&pa, "README"))["text"], "edited");
    assert_eq!(b.call(read(&pb, "README"))["text"], "initial");
}
#[test]
#[ignore = "Requiere sockets Unix y procesos locales"]
fn files_reject_escape_binary_and_overflow_without_losing_session() {
    let (h, mut a, pa, _, _) = setup();
    let root = h.dir.path().join("a");
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), "blocked").unwrap();
    fs::write(root.join("bin"), [0, 1]).unwrap();
    fs::write(root.join("large"), vec![b'x'; 16384]).unwrap();
    std::os::unix::fs::symlink("../b", root.join("link")).unwrap();
    fs::hard_link(h.dir.path().join("b/README"), root.join("hard")).unwrap();
    for path in [
        "../b/README",
        "link/README",
        "hard",
        "bin",
        "large",
        ".git/config",
        "/README",
        "./README",
    ] {
        assert_eq!(a.call(read(&pa, path))["type"], "error", "{path}");
    }
    for i in 0..70 {
        fs::write(root.join(format!("d{i:02}")), "").unwrap();
    }
    let page = a.call(op(&pa, json!({"action":"list"})));
    assert_eq!(page["more"], true, "{page}");
    assert_eq!(page["entries"].as_array().unwrap().len(), 64);
    let next = a.call(op(
        &pa,
        json!({"action":"list","after":page["entries"][63]["name"]}),
    ));
    assert_eq!(next["more"], false);
    assert_eq!(next["entries"].as_array().unwrap().len(), 9);
    assert_eq!(a.call(read(&pa, "README"))["text"], "initial");
}

#[test]
#[ignore = "Requiere sockets Unix y procesos locales"]
fn file_save_rejects_readonly_and_replaced_roots() {
    use std::os::unix::fs::PermissionsExt;
    let (h, mut a, pa, _, _) = setup();
    let root = h.dir.path().join("a");
    let file = root.join("README");
    let old = a.call(read(&pa, "README"));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    assert_eq!(a.call(save(&pa, &old["revision"]))["type"], "error");
    fs::rename(&root, h.dir.path().join("old")).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(&file, "initial").unwrap();
    assert_eq!(
        a.call(save(&pa, &old["revision"]))["code"],
        "permission_denied"
    );
    assert_eq!(fs::read_to_string(file).unwrap(), "initial");
}

#[test]
#[ignore = "Local CLI and Unix socket"]
fn cli_save_preserves_the_bytes_after_the_permission_line() {
    use std::{io::Write, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let project = dir.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("notes.md"), "initial").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(dir.path())
        .arg("--issue-files")
        .arg(&project)
        .arg("--issue-edit")
        .arg(&project)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut grants = BufReader::new(child.stdout.take().unwrap()).lines();
    let ticket = grants.next().unwrap().unwrap().parse().unwrap();
    let edit = grants.next().unwrap().unwrap();
    let h = Host { dir, child, ticket };
    let invoke = |args: &[&str], input: String| {
        let mut cli =
            Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"))
                .arg("--project")
                .arg(&project)
                .arg("--host-profile")
                .arg(h.dir.path())
                .arg("files")
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
        cli.stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = cli.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let doc = invoke(&["read", "notes.md"], format!("{}\n", h.ticket));
    let payload = "\n  título 🐐\nsegunda línea\r\n";
    let saved = invoke(
        &[
            "save",
            "notes.md",
            "--revision",
            doc["revision"].as_str().unwrap(),
        ],
        format!("{edit}\r\n{payload}"),
    );
    assert_eq!(saved["type"], "file_saved");
    assert_eq!(
        fs::read_to_string(project.join("notes.md")).unwrap(),
        payload
    );
}

#[test]
#[ignore = "Unix socket, isolated documents"]
fn file_pages_roundtrip_long_path_and_reject_overflow_on_same_session() {
    use legion_client::unix::Live;
    use legion_protocol::{
        Command as Op, ErrorCode, Reply,
        capabilities::{Capabilities, EngineCapability::*},
        files::{FileOp, MAX_DOCUMENT},
    };
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let root = dir.path().join("project");
    let path = format!(
        "{}/{}/{}/quoted-\"🐐\".txt",
        "a".repeat(220),
        "b".repeat(220),
        "c".repeat(220)
    );
    let file = root.join(&path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let original = "ñ".repeat(7900);
    fs::write(&file, &original).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(dir.path())
        .arg("--issue-edit")
        .arg(&root)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let ticket = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap()
        .parse()
        .unwrap();
    let h = Host { dir, child, ticket };
    let mut live = Live::open_with_proof(
        &h.dir.path().join("legion.sqlite3"),
        Some(h.dir.path()),
        &root,
        Capabilities {
            engine: [Workspace, Files, FileWrite].into(),
            ..Default::default()
        },
        Some(ticket),
    )
    .unwrap();
    let project = live.project();
    let read = || Op::Files {
        project,
        operation: FileOp::Read { path: path.clone() },
    };
    let Reply::Document { text, revision, .. } = live.call(read()).unwrap() else {
        panic!()
    };
    assert_eq!(text, original);
    let save = |text| Op::Files {
        project,
        operation: FileOp::Save {
            path: path.clone(),
            revision: revision.clone(),
            text,
        },
    };
    // The full save request exceeds one frame even though the text alone fits.
    let first = save(original.clone());
    assert!(serde_json::to_vec(&Request::new(first)).unwrap().len() > legion_protocol::MAX_FRAME);
    assert!(matches!(
        live.call(save(original.clone())).unwrap(),
        Reply::FileSaved { .. }
    ));
    for size in [MAX_DOCUMENT + 1, legion_protocol::pages::MAX_MESSAGE + 1] {
        let err = live.call(save("x".repeat(size))).unwrap_err();
        assert_eq!(
            err.downcast_ref::<ErrorCode>(),
            Some(&ErrorCode::InvalidRequest)
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
    }
    let full = "\u{1}".repeat(MAX_DOCUMENT - 4) + "🐐";
    let Reply::FileSaved { revision: new, .. } = live.call(save(full.clone())).unwrap() else {
        panic!()
    };
    assert!(
        matches!(live.call(read()).unwrap(),Reply::Document{text,revision,..} if text==full && revision==new)
    );
    assert_eq!(
        live.call(save(original))
            .unwrap_err()
            .downcast_ref::<ErrorCode>(),
        Some(&ErrorCode::PatchConflict)
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), full);
    fs::write(&file, "x".repeat(MAX_DOCUMENT + 1)).unwrap();
    assert!(live.call(read()).is_err());
    fs::write(&file, "still connected").unwrap();
    assert!(
        matches!(live.call(read()).unwrap(),Reply::Document{text,..} if text=="still connected")
    );
}
