use super::*;
use std::{fs, io::Write, os::unix::fs::PermissionsExt};

fn launch_usage(path: &Path) -> (Child, Vec<Uuid>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_legion-host"));
    cmd.arg("--profile")
        .arg(path)
        .env("LEGION_CLAUDE_USAGE_FILE", path.join("meter"))
        .env_remove("LEGION_GO_KEY_FILE");
    for flag in [
        "instances",
        "usage",
        "usage",
        "usage-refresh",
        "usage-refresh",
    ] {
        cmd.arg(format!("--issue-{flag}")).arg(path.join("a"));
    }
    let mut child = cmd.stdout(Stdio::piped()).spawn().unwrap();
    let keys = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .take(5)
        .map(|k| k.unwrap().parse().unwrap())
        .collect();
    (child, keys)
}
fn call(h: &Host, key: Uuid, args: &[&str]) -> Value {
    let mut child =
        Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"))
            .arg("--host-profile")
            .arg(h.dir.path())
            .arg("--project")
            .arg(h.dir.path().join("a"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
    writeln!(child.stdin.take().unwrap(), "{key}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
#[ignore = "Unix socket, isolated Claude status line fixture"]
fn usage_grants_cache_restart_and_redaction() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    for root in ["a", "b"] {
        fs::create_dir(dir.path().join(root)).unwrap();
    }
    let file = dir.path().join("meter");
    fs::write(&file,json!({"session_id":"private-detail","rate_limits":{"five_hour":{"used_percentage":35,"resets_at":4102444800u64}}}).to_string()).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let (child, keys) = launch_usage(dir.path());
    let mut h = Host {
        dir,
        child,
        ticket: keys[0],
    };
    let mut c = h.raw();
    let handshake = |key: Uuid| json!({"op":"negotiate","requested":{"engine":["workspace","instances","usage","refresh_usage","chat"]},"proof":key});
    c.call(handshake(keys[0]));
    let open = |name: &str| json!({"op":"project_open","root":h.dir.path().join(name)});
    let p = c.call(open("a"))["project"].clone();
    let other = c.call(open("b"))["project"].clone();
    for name in ["A", "B"] {
        let r=c.call(json!({"op":"instances","project":p,"operation":{"action":"register","alias":name,"target":{"adapter":"claude","role":"chat"}}}));
        assert_eq!(r["type"], "instances");
    }
    let fetch = json!({"op":"usage","project":p,"refresh":"claude"});
    assert_eq!(c.call(fetch.clone())["code"], "permission_denied");
    let mut reader = h.raw();
    reader.call(handshake(keys[1]));
    assert_eq!(reader.call(fetch.clone())["code"], "permission_denied");
    assert_eq!(
        reader.call(json!({"op":"usage","project":other}))["code"],
        "permission_denied"
    );
    let t=c.call(json!({"op":"chat","project":p,"operation":{"action":"create","title":"local"}}))["thread"].clone();
    assert_eq!(c.call(json!({"op":"chat","project":p,"operation":{"action":"send_local","thread":t,"key":Uuid::new_v4(),"text":"test"}}))["duplicate"],false);
    let before = call(&h, keys[2], &["/usage"]);
    assert_eq!(before["project_chat_turns"], json!({"cabra":1}));
    assert_eq!(before["accounts"][0]["state"], "unknown");
    let result = call(&h, keys[3], &["/usage", "--refresh", "claude"]);
    assert_eq!(result["accounts"].as_array().unwrap().len(), 1);
    let account = &result["accounts"][0];
    assert_eq!(account["aliases"], json!(["A", "B"]));
    assert_eq!(account["state"], "observed");
    assert_eq!(account["snapshot"]["windows"][0]["remaining_percent"], 65.0);
    assert!(!result.to_string().contains("private-detail"));
    drop((c, reader));
    h.child.kill().unwrap();
    h.child.wait().unwrap();
    fs::remove_file(&file).unwrap();
    let (child, keys) = launch_usage(h.dir.path());
    h.child = child;
    let cached = call(&h, keys[1], &["usage"]);
    assert_eq!(cached["accounts"][0]["snapshot"], account["snapshot"]);
    let mut refresh = h.raw();
    refresh.call(handshake(keys[3]));
    let r = refresh.call(fetch.clone());
    assert_eq!(r["report"]["refresh_failed"], "claude");
    assert_eq!(r["report"]["accounts"][0]["state"], "stale");
    assert_eq!(r["report"]["accounts"][0]["snapshot"], account["snapshot"]);
    assert_eq!(refresh.call(fetch)["code"], "permission_denied");
    assert_eq!(
        call(&h, keys[2], &["/usage"])["accounts"][0]["state"],
        "stale"
    );
}
