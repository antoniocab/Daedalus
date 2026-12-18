use super::*;
use std::process::Command;

fn cli(h: &Host) -> Command {
    let mut c = Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"));
    c.arg("--db")
        .arg(h.dir.path().join("legion.sqlite3"))
        .arg("--project")
        .arg(h.dir.path());
    c
}
fn run(h: &Host, args: &[&str]) -> Value {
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
