use super::*;
use std::{fs, io::Write, os::unix::fs::PermissionsExt};

fn launch_registry(path: &Path) -> (Child, Vec<Uuid>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_legion-host"));
    cmd.env("LEGION_CODEX_PROFILES", "small")
        .env("CODEX_HOME", path)
        .arg("--profile")
        .arg(path);
    for name in ["alpha", "beta", "alpha"] {
        cmd.arg("--issue-instances").arg(path.join(name));
    }
    let mut child = cmd.stdout(Stdio::piped()).spawn().unwrap();
    let keys = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .take(3)
        .map(|k| k.unwrap().parse().unwrap())
        .collect();
    (child, keys)
}
fn client(h: &Host, key: Uuid, root: &str) -> (Client, Value) {
    let mut c = h.raw();
    let ready=c.call(json!({"op":"negotiate","requested":{"engine":["workspace","instances","external_chat","run_cycles"]},"proof":key}));
    assert_eq!(
        ready["granted"]["engine"],
        json!(["workspace", "instances"])
    );
    let p = c.call(json!({"op":"project_open","root":h.dir.path().join(root)}))["project"].clone();
    assert!(p.is_string());
    (c, p)
}
fn op(project: &Value, operation: Value) -> Value {
    json!({"op":"instances","project":project,"operation":operation})
}
fn add(alias: &str, adapter: &str) -> Value {
    json!({"action":"register","alias":alias,"target":{"adapter":adapter,"role":"chat"}})
}
#[test]
#[ignore = "Unix socket and CLI, no provider calls"]
fn instance_profiles_are_stable_across_projects_and_restart() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    for root in ["alpha", "beta"] {
        fs::create_dir(dir.path().join(root)).unwrap();
    }
    let (child, keys) = launch_registry(dir.path());
    let mut h = Host {
        dir,
        child,
        ticket: keys[0],
    };
    let (mut a, pa) = client(&h, keys[0], "alpha");
    let (mut b, pb) = client(&h, keys[1], "beta");
    let list = json!({"action":"list"});
    assert_eq!(a.call(op(&pb, list.clone()))["code"], "permission_denied");
    let first = a.call(op(&pa, add("one", "codex")));
    let entry = first["entries"][0].clone();
    assert!(entry["id"].is_string(), "{first}");
    assert!(entry["profile"].is_string());
    assert_eq!(first, a.call(op(&pa, add("one", "codex"))));
    assert_eq!(
        a.call(op(&pa, add("One", "claude")))["code"],
        "task_conflict"
    );
    let mut named = add("extra", "codex");
    named["config_profile"] = json!("small");
    assert_eq!(a.call(op(&pa, named.clone()))["code"], "permission_denied");
    fs::write(
        h.dir.path().join("small.config.toml"),
        "# synthetic overlay",
    )
    .unwrap();
    let row = a.call(op(&pa, named))["entries"][0].clone();
    assert_eq!(row["profile"], entry["profile"]);
    assert_eq!(row["config_profile"], "small");
    fs::remove_file(h.dir.path().join("small.config.toml")).unwrap();
    assert_eq!(
        a.call(op(&pa, list.clone()))["entries"][0]["state"],
        "unavailable"
    );
    a.call(op(&pa, json!({"action":"remove","id":row["id"]})));
    let second = b.call(op(&pb, add("two", "codex")));
    assert_eq!(second["entries"][0]["profile"], entry["profile"]);
    assert_ne!(second["entries"][0]["id"], entry["id"]);
    let other = b.call(op(&pb, add("z", "claude")));
    assert_ne!(other["entries"][1]["profile"], entry["profile"]);
    let delete = json!({"action":"remove","id":entry["id"]});
    assert_eq!(b.call(op(&pb, delete.clone()))["code"], "unknown_task");
    assert_eq!(
        a.call(op(&pa, add("bad", "bogus")))["code"],
        "unknown_provider"
    );
    let mut forged = add("forged", "codex");
    forged["profile"] = json!(Uuid::new_v4());
    assert!(serde_json::from_value::<legion_protocol::Command>(op(&pa, forged)).is_err());
    let mut wrong = add("wrong", "codex");
    wrong["thread"] = json!(Uuid::new_v4());
    assert_eq!(a.call(op(&pa, wrong))["code"], "unknown_thread");
    drop((a, b));
    h.child.kill().unwrap();
    h.child.wait().unwrap();
    let (child, keys) = launch_registry(h.dir.path());
    h.child = child;
    let (mut c, p) = client(&h, keys[0], "alpha");
    assert_eq!(c.call(op(&p, list)), first);
    let mut cli =
        Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"))
            .arg("--host-profile")
            .arg(h.dir.path())
            .arg("--project")
            .arg(h.dir.path().join("alpha"))
            .args([
                "instances",
                "register",
                "two",
                "codex",
                "--role",
                "executor",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
    writeln!(cli.stdin.take().unwrap(), "{}", keys[2]).unwrap();
    let out = cli.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let rows: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows[1]["profile"], entry["profile"]);
    assert_eq!(
        c.call(op(&p, delete))["entries"].as_array().unwrap().len(),
        1
    );
}

#[test]
#[ignore = "Unix socket and synthetic stored instance specs"]
fn incompatible_instances_do_not_hide_the_healthy_registry() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    for root in ["alpha", "beta"] {
        fs::create_dir(dir.path().join(root)).unwrap();
    }
    let mut store = legion::Store::open_catalog(&dir.path().join("legion.sqlite3")).unwrap();
    let p = store.register_project(&dir.path().join("alpha")).unwrap();
    assert!(store.select_project(p).unwrap());
    store
        .register_instance("bad", "opencode", "DO_NOT_PERSIST", None)
        .unwrap();
    store
        .register_instance(
            "legacy",
            "codex",
            r#"[{"adapter":"codex","role":"chat","effort":"obsolete"},null]"#,
            None,
        )
        .unwrap();
    drop(store);
    let (child, keys) = launch_registry(dir.path());
    let h = Host {
        dir,
        child,
        ticket: keys[0],
    };
    let (mut c, p) = client(&h, keys[0], "alpha");
    let r = c.call(op(&p, add("ok", "cabra")));
    assert_eq!(r["type"], "instances", "{r}");
    assert!(!r.to_string().contains("DO_NOT_PERSIST"));
    assert!(!r.to_string().contains("obsolete"));
    for row in &r["entries"].as_array().unwrap()[..2] {
        assert_eq!(row["state"], "incompatible");
        assert_eq!(row["issue"], "invalid_request");
        assert!(row["target"].is_null());
    }
    assert_eq!(r["entries"][2]["state"], "idle");
    assert_eq!(c.call(op(&p, json!({"action":"list"}))), r);
    let removed = c.call(op(
        &p,
        json!({"action":"remove","id":r["entries"][0]["id"]}),
    ));
    assert_eq!(removed["entries"].as_array().unwrap().len(), 2);
}
