use super::*;
use std::process::Command;

pub(super) fn cli(h: &Host) -> Command {
    let mut c = Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"));
    c.arg("--db")
        .arg(h.dir.path().join("legion.sqlite3"))
        .arg("--project")
        .arg(h.dir.path());
    c
}
pub(super) fn run(h: &Host, args: &[&str]) -> Value {
    let out = cli(h).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    if out.stdout.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

#[test]
#[ignore = "Requiere ambos binarios del workspace y sockets Unix"]
fn cli_uses_host_and_preserves_cold_keys_and_order() {
    let mut h = host();
    let add = ["goal", "add", "demo", "--key", "ticket-A"];
    let first = run(&h, &add);
    assert_eq!(first["id"], 1);
    assert_eq!(run(&h, &add), first);
    assert_eq!(run(&h, &["goal", "pause", "1"])["state"], "paused");
    assert_eq!(run(&h, &["goal", "resume", "1"])["state"], "queued");
    assert_eq!(run(&h, &["goal", "cancel", "1"])["state"], "cancelled");
    run(&h, &["goal", "add", "another"]);
    let list = run(&h, &["goal", "list"]);
    assert_eq!(list[0]["id"], 2);
    let events = run(&h, &["history", "1"]);
    assert_eq!(events.as_array().unwrap().len(), 4);
    assert_eq!(events[3]["state"], "cancelled");
    assert_eq!(run(&h, &["memory", "1"]), json!([]));
    let out = cli(&h).args(["pilot", "--key", "never"]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("profile_busy"));
    assert!(!h.dir.path().join("diagnostics.sqlite3").exists());
    h.child.kill().unwrap();
    h.child.wait().unwrap();
    assert_eq!(run(&h, &add)["id"], 1);
    assert_eq!(run(&h, &["goal", "list"]), list);
    assert_eq!(run(&h, &["history", "1"]), events);
}

#[test]
#[ignore = "Requiere ambos binarios del workspace y sockets Unix"]
fn cli_shares_graph_settings_and_preview_without_models() {
    let h = host();
    let id = run(&h, &["remember", "Daedalus", "usa", "Legion"]);
    assert_eq!(run(&h, &["recall", "Daedalus"])[0]["id"], id);
    run(&h, &["forget", &id.to_string()]);
    assert_eq!(run(&h, &["recall", "Daedalus"]), json!([]));
    let mode = run(
        &h,
        &[
            "mode",
            "direct",
            "claude",
            "--model",
            "opus",
            "--executor",
            "sonnet",
        ],
    );
    assert_eq!(run(&h, &["mode", "show"]), mode);
    let automatic = run(&h, &["effort", "auto", "--levels", "low,high,max"]);
    assert_eq!(automatic["automatic"], true);
    let manual = run(&h, &["effort", "manual", "--effort", "low"]);
    assert_eq!(manual["levels"], automatic["levels"]);
    assert_eq!(manual["manual"]["effort"], "low");
    assert_eq!(run(&h, &["effort", "show"]), manual);
    assert!(run(&h, &["effort", "preview", "tiny"]).is_object());
    let check = cli(&h)
        .args(["chat", "--check", "--bin", "/bin/echo"])
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert_eq!(
        run(
            &h,
            &[
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "codex"
            ]
        )["eligible"],
        json!(["codex"])
    );
}

#[test]
#[ignore = "Requiere ambos binarios del workspace y sockets Unix"]
fn explicit_profile_never_falls_back_to_another_database() {
    let h = host();
    let db = h.dir.path().join("wrong.db");
    let out = Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"))
        .arg("--db")
        .arg(&db)
        .arg("--host-profile")
        .arg(h.dir.path())
        .args(["goal", "list"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!db.exists());
    assert!(!h.dir.path().join("legion.sqlite3").exists());
    let out = cli(&h)
        .arg("--host-profile")
        .arg(h.dir.path())
        .args(["goal", "list"])
        .output()
        .unwrap();
    assert!(out.status.success());
}

#[test]
#[ignore = "Requiere ambos binarios del workspace y sockets Unix"]
fn disconnect_before_hello_does_not_stop_host() {
    let h = host();
    drop(h.raw());
    assert_eq!(run(&h, &["goal", "list"]), json!([]));
    let out = Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"))
        .arg("--host-profile")
        .arg(h.dir.path())
        .arg("--project")
        .arg(h.dir.path())
        .args(["goal", "list"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        h.connect().call(json!({"op":"project_next","after":null}))["code"],
        "permission_denied"
    );
}

#[test]
#[ignore = "Requiere ambos binarios y sockets Unix. Solo Cabra local"]
fn chat_cli_reconnects_paginates_and_deduplicates() {
    let mut h = host();
    let t = run(&h, &["thread", "new", "prueba"]);
    let id = t.as_str().unwrap();
    let key = Uuid::new_v4().to_string();
    run(&h, &["thread", "draft", id, "hola"]);
    let send = ["thread", "send", id, "--key", &key];
    assert_eq!(run(&h, &send)["duplicate"], false);
    assert_eq!(run(&h, &send)["duplicate"], true);
    let mut page = run(&h, &["thread", "resume", id, "--limit", "1"]);
    for _ in 0..20 {
        if page["last_seq"] == 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        page = run(&h, &["thread", "resume", id, "--limit", "1"]);
    }
    assert_eq!(page["last_seq"], 4);
    assert_eq!(page["events"].as_array().unwrap().len(), 1);
    assert_eq!(page["draft"]["text"], "");
    h.restart();
    assert_eq!(run(&h, &send)["duplicate"], true);
    let tail = run(&h, &["thread", "resume", id, "--after", "2"]);
    assert_eq!(tail["events"][0]["body"]["text"], "hola");
    assert_eq!(tail["events"][1]["body"]["kind"], "completed");
    run(&h, &["thread", "archive", id]);
    assert_eq!(run(&h, &["thread", "list"]), json!([]));
    assert_eq!(run(&h, &["thread", "list", "--archived"])[0][0], id);
    run(&h, &["thread", "archive", id, "--undo"]);
    let fork = run(&h, &["thread", "fork", id, "rama"]);
    assert_ne!(fork, t);
    run(
        &h,
        &["thread", "compact", fork.as_str().unwrap(), "resumen"],
    );
    assert_eq!(run(&h, &["thread", "resume", id])["last_seq"], 6);
}

#[test]
#[ignore = "Requiere sockets Unix"]
fn chat_requires_grant_and_scopes_cursors_to_the_project() {
    let h = host();
    let mut c = h.raw();
    c.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat"]}}));
    let p = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let other = tempfile::tempdir().unwrap();
    let q = c.call(json!({"op":"project_open","root":other.path()}))["project"].clone();
    let create = json!({"op":"chat","project":p,"operation":{"action":"create","title":"A"}});
    assert_eq!(
        h.connect().call(create.clone())["code"],
        "permission_denied"
    );
    let id = c.call(create)["thread"].clone();
    assert!(id.is_string());
    let event = |project: Value| json!({"op":"chat","project":project,"operation":{"action":"event","thread":id,"after":1}});
    assert_eq!(c.call(event(q))["code"], "unknown_thread");
    assert_eq!(c.call(event(p))["code"], "invalid_cursor");
}

#[test]
#[ignore = "Unix sockets and both debug binaries"]
fn saved_team_survives_restart_and_stays_with_its_project() {
    let mut h = host();
    run(
        &h,
        &[
            "mode",
            "team",
            "--coordinator",
            "opencode",
            "--worker",
            "claude",
            "--worker",
            "codex",
            "--default-worker",
            "  CoDeX ",
            "--participate",
        ],
    );
    let second = h.dir.path().join("second");
    std::fs::create_dir(&second).unwrap();
    let other = |h: &Host, args: &[&str]| {
        let out =
            Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"))
                .arg("--db")
                .arg(h.dir.path().join("legion.sqlite3"))
                .arg("--project")
                .arg(&second)
                .args(args)
                .output()
                .unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    other(
        &h,
        &[
            "mode",
            "direct",
            "claude",
            "--model",
            "opus",
            "--executor",
            "sonnet",
        ],
    );
    h.child.kill().unwrap();
    h.child.wait().unwrap();
    (h.child, h.ticket) = launch(h.dir.path());
    let saved = run(&h, &["mode", "plan"]);
    assert_eq!(saved["selected"], "codex");
    assert_eq!(saved["participation"], "participate");
    assert_eq!(saved["executors"], json!(["claude", "codex", "opencode"]));
    assert_eq!(
        other(&h, &["mode", "plan"])["participation"],
        "coordinate_only"
    );
    assert_eq!(other(&h, &["mode", "show"])["native"]["executor"], "sonnet");
    assert!(
        !cli(&h)
            .args([
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "claude",
                "--default-worker",
                "codex"
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(run(&h, &["mode", "plan"]), saved);
}
