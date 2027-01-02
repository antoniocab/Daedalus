use super::*;
use std::{io::Write, os::unix::fs::PermissionsExt, process::ChildStdout};

fn proof(pipe: &mut BufReader<ChildStdout>) -> Uuid {
    let mut line = String::new();
    pipe.read_line(&mut line).unwrap();
    line.trim()
        .parse()
        .expect("private pipe did not issue a proof")
}

fn renewable() -> (Host, BufReader<ChildStdout>) {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let path = dir.path();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .args(["--issue-desktop", "--renew-desktop", "--profile"])
        .arg(path)
        .env_clear()
        .env("HOME", path)
        .env("PATH", path)
        .env("TMPDIR", path)
        .env("LEGION_CLAUDE_USAGE_FILE", path.join("meter"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let ticket = proof(&mut out);
    (Host { child, dir, ticket }, out)
}
fn renew(host: &mut Host, pipe: &mut BufReader<ChildStdout>) -> Uuid {
    host.child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"renew\n")
        .unwrap();
    proof(pipe)
}
fn authorize(c: &mut Client, p: &Value, permission: &str) {
    let reply = c.call(request(p, permission));
    assert_eq!(reply["active"]["permission"], permission, "{reply}");
    assert_eq!(reply["active"]["project"], *p);
    assert!(
        reply["requestable"]
            .as_array()
            .unwrap()
            .contains(&json!(permission))
    );
    assert_eq!(
        reply["active"]["single_use"],
        !matches!(
            permission,
            "files" | "terminal" | "git" | "usage" | "instances" | "computer_use"
        )
    );
    assert!(reply["active"]["remaining_ms"].as_u64().unwrap() <= 60_000);
    assert!(!reply["active"]["actions"].as_array().unwrap().is_empty());
}

#[test]
#[ignore = "Unix sockets and launcher pipes"]
fn rotation_invalidates_old_socket_pending_proofs_and_active_grants() {
    let (mut h, mut pipe) = renewable();
    let repo = tempfile::tempdir().unwrap();
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let p = open(&mut c, repo.path());
    authorize(&mut c, &p, "apply");
    c.call(json!({"op":"background","enabled":true}));
    let revoked = renew(&mut h, &mut pipe);
    assert!(line(&mut c.stream).unwrap().is_none());
    let next = renew(&mut h, &mut pipe);
    for invalid in [h.ticket, revoked, Uuid::new_v4()] {
        denied(&mut h.raw(), hello(Some(invalid)));
    }
    let mut guest = h.raw();
    guest.call(hello(None));
    denied(&mut guest, request(&p, "apply"));
    denied(&mut guest, json!({"op":"background","enabled":false}));
    let mut owner = h.raw();
    assert_eq!(owner.call(hello(Some(next)))["pid"], h.child.id());
    denied(&mut h.raw(), hello(Some(next)));
    let state = owner.call(status());
    assert_eq!(state["background"], true);
    assert!(state["active"].is_null());
    assert_eq!(
        owner.call(json!({"op":"background","enabled":false}))["background"],
        false
    );
    authorize(&mut owner, &p, "approve");
    drop(owner);
    let next = renew(&mut h, &mut pipe);
    let mut c = h.raw();
    c.call(hello(Some(next)));
    assert!(c.call(status())["active"].is_null());
    authorize(&mut c, &p, "apply");
}

fn git_change(c: &mut Client, p: &Value, change: Value) {
    let mut cmd = json!({"op":"git_change","project":p,"change":change});
    authorize(c, p, "git");
    let review = c.call(cmd.clone());
    assert_eq!(review["type"], "git_review", "{review}");
    cmd["confirm"] = review["review"]["confirmation"].clone();
    denied(c, cmd.clone());
    authorize(c, p, change["action"].as_str().unwrap());
    assert_eq!(c.call(cmd.clone())["type"], "git_changed");
    denied(c, cmd);
}

#[test]
#[ignore = "Two temporary repositories, Git and local PTYs"]
fn two_projects_share_one_controller_through_reconnect_and_rejection() {
    let (mut h, mut pipe) = renewable();
    let mut c = h.raw();
    let hello = json!({"op":"negotiate","proof":h.ticket,"requested":{"engine":["workspace","chat","settings","session_control"]}});
    let ready = c.call(hello);
    assert_eq!(ready["pid"], h.child.id());
    assert!(
        !ready["capabilities"]
            .as_array()
            .unwrap()
            .contains(&json!("cycle.run"))
    );
    let [p, q] = ["a", "b"].map(|name| {
        let path = h.dir.path().join(name);
        fs::create_dir(&path).unwrap();
        for args in [
            &["init", "-b", "main"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.invalid"],
        ] {
            git::git(&path, args);
        }
        fs::write(path.join("README"), name).unwrap();
        git::git(&path, &["add", "README"]);
        git::git(&path, &["commit", "-qm", "initial"]);
        open(&mut c, &path)
    });
    let terms = [&p, &q].map(|project| {
        authorize(&mut c, project, "terminal");
        let reply = c.call(terminal::open(project));
        assert_eq!(reply["type"], "terminal_opened", "{reply}");
        reply["id"].clone()
    });
    assert!(c.call(json!({"op":"release_permission"}))["active"].is_null());
    denied(&mut c, terminal::action(&q, &terms[1], "read"));
    authorize(&mut c, &q, "terminal");
    assert_eq!(
        c.call(terminal::action(&q, &terms[1], "read"))["type"],
        "terminal_data"
    );
    denied(&mut c, terminal::action(&p, &terms[0], "read"));
    denied(&mut c, terminal::action(&q, &terms[0], "read"));
    authorize(&mut c, &p, "files");
    let doc = c.call(files::read(&p, "README"));
    authorize(&mut c, &p, "file_write");
    assert_ne!(c.call(files::save(&p, &doc["revision"]))["type"], "error");
    authorize(&mut c, &p, "git");
    let git_status =
        |project: &Value| json!({"op":"git","project":project,"operation":{"action":"status"}});
    denied(&mut c, git_status(&q));
    assert_eq!(c.call(git_status(&p))["type"], "git_status");
    for action in ["stage", "unstage", "stage"] {
        git_change(&mut c, &p, json!({"action":action,"path":"README"}));
    }
    git_change(&mut c, &p, json!({"action":"commit","message":"reviewed"}));
    authorize(&mut c, &p, "terminal");
    assert_eq!(
        c.call(terminal::action(&p, &terms[0], "close"))["type"],
        "terminal_ack"
    );
    c.call(json!({"op":"revoke_permission"}));
    authorize(&mut c, &q, "terminal");
    assert_eq!(
        c.call(terminal::action(&q, &terms[1], "read"))["code"],
        "not_active"
    );
    assert_eq!(
        fs::read_to_string(h.dir.path().join("b/README")).unwrap(),
        "b"
    );
    turns_and_meter(&h, &mut c, &p, &q);
    // Drop the socket, not the helper. No static tickets were issued.
    c.call(json!({"op":"background","enabled":true}));
    drop(c);
    let next = renew(&mut h, &mut pipe);
    let mut c = h.raw();
    assert_eq!(c.call(json!({"op":"negotiate","proof":next,"requested":{"engine":["workspace","chat","settings","session_control","memory"]}}))["pid"],h.child.id());
    assert!(c.call(status())["active"].is_null());
    assert_eq!(
        c.call(json!({"op":"background","enabled":false}))["background"],
        false
    );
    #[cfg(target_os = "macos")]
    run_to_rejection(&h, &mut c, &p, &q);
}

fn install(path: &Path, name: &str, script: &str) {
    let exe = path.join(name);
    fs::write(&exe, script).unwrap();
    fs::set_permissions(exe, fs::Permissions::from_mode(0o700)).unwrap();
}

fn turns_and_meter(h: &Host, c: &mut Client, p: &Value, q: &Value) {
    use streaming::{chat, watch};
    install(h.dir.path(), "codex", providers::FAKE);
    let t = c.call(chat(
        p,
        json!({"action":"create","title":"two independent consents"}),
    ))["thread"]
        .clone();
    let mut cursor = 0;
    for i in 1..=2 {
        let turn = |project| {
            chat(
                project,
                json!({"action":"send_provider","target":{"provider":"codex","model":"test","effort":"low"},"text":"hello","history":false,"key":Uuid::new_v4(),"thread":t}),
            )
        };
        denied(c, turn(p));
        authorize(c, p, "external_chat");
        denied(c, turn(q));
        let sent = c.call(turn(p));
        assert_eq!(sent["duplicate"], false, "{sent}");
        denied(c, turn(p));
        let mut frame = c.call(watch(p, &t, cursor));
        let mut done = 0;
        while frame["type"] == "chat_event" || frame["type"] == "chat_pending" {
            if frame["type"] == "chat_event" {
                cursor += 1;
                assert_eq!(frame["seq"], cursor);
                done += usize::from(frame["body"]["kind"] == "completed");
            }
            frame = c.read();
        }
        assert_eq!(frame["type"], "end");
        assert_eq!(done, 1);
        assert_eq!(
            fs::read_to_string(h.dir.path().join("calls"))
                .unwrap()
                .lines()
                .count(),
            i
        );
    }
    let file = h.dir.path().join("meter");
    fs::write(
        &file,
        json!({"rate_limits":{"five_hour":{"used_percentage":35,"resets_at":4102444800u64}}})
            .to_string(),
    )
    .unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let register = json!({"op":"instances","project":p,"operation":{"action":"register","alias":"A","target":{"adapter":"claude","role":"chat"}}});
    authorize(c, p, "instances");
    denied(c, register.clone());
    authorize(c, p, "register_instance");
    assert_eq!(c.call(register)["type"], "instances");
    for _ in 0..2 {
        let fetch = |project: &Value| json!({"op":"usage","project":project,"refresh":"claude"});
        authorize(c, p, "usage");
        denied(c, fetch(p));
        authorize(c, p, "refresh_usage");
        denied(c, fetch(q));
        let r = c.call(fetch(p));
        assert_eq!(r["type"], "usage", "{r}");
        assert_eq!(
            r["report"]["accounts"][0]["snapshot"]["windows"][0]["remaining_percent"], 65.0,
            "{r}"
        );
        denied(c, fetch(p));
    }
}

// Real local verification and review, with only scripted providers on PATH.
#[cfg(target_os = "macos")]
fn run_to_rejection(h: &Host, c: &mut Client, p: &Value, q: &Value) {
    let root = h.dir.path().join("a");
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        include_str!("../../../piloto/ciclo/Cargo.toml"),
    )
    .unwrap();
    fs::write(
        root.join("Cargo.lock"),
        include_str!("../../../piloto/ciclo/Cargo.lock"),
    )
    .unwrap();
    let source = "pub fn value() -> u8 { 1 }\n#[test] fn check() { assert_eq!(value(), 2); }\n";
    fs::write(root.join("src/lib.rs"), source).unwrap();
    fs::create_dir(root.join("tests")).unwrap();
    fs::write(
        root.join("tests/value.rs"),
        "#[test] fn old() { assert_eq!(reloj_legion::value(), 2); }",
    )
    .unwrap();
    install(
        h.dir.path(),
        "opencode",
        r#"#!/usr/bin/python3
import sys,json
msg=sys.stdin.read()
data=dict(approved=True,review='verified') if 'revisor final' in msg else dict(worker='codex',task='Cambia el valor al esperado')
print(json.dumps(dict(type='text',part=dict(text=json.dumps(data)))))
"#,
    );
    install(
        h.dir.path(),
        "codex",
        r#"#!/usr/bin/python3
import sys,json,pathlib
sys.stdin.read()
p=pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1])
p.write_text(json.dumps([dict(file='src/lib.rs',before='{ 1 }',after='{ 2 }'),
 dict(file='tests/value.rs',before='fn old()',after='fn value()'),
 dict(file='tests/extra.rs',before='',after='#[test] fn extra() { assert_eq!(reloj_legion::value(), 2); }')]))
"#,
    );
    let mode = json!({"mode":"team","team":{"coordinator":"opencode","workers":["codex"],"role":"coordinate_only"}});
    let settings =
        json!({"op":"settings","project":p,"operation":{"action":"set_mode","value":mode}});
    assert_eq!(c.call(settings)["type"], "saved");
    let origin = c.call(streaming::chat(
        p,
        json!({"action":"create","title":"cycle origin"}),
    ))["thread"]
        .clone();
    assert!(origin.is_string());
    let run = |project: &Value| json!({"op":"cycle","project":project,"operation":{"action":"run","job":{"thread":origin,"key":"dynamic","task":"Corrige el valor","files":["src/lib.rs","test:tests/value.rs","+tests/extra.rs"],"context":[],"attempts":1,"coordinator_model":"opencode/test-free","worker_model":"gpt-6-luna"}}});
    denied(c, run(p));
    authorize(c, p, "run");
    denied(c, run(q));
    let accepted = c.call(run(p));
    assert_eq!(accepted["objective"], "Corrige el valor");
    let goal = accepted["goal"]
        .as_i64()
        .unwrap_or_else(|| panic!("{accepted}"));
    denied(c, run(p));
    let info = c.call(streaming::chat(p, json!({"action":"info","thread":origin})));
    assert_eq!(info["cycle_goal"], goal);
    let check = json!({"op":"goal_status","project":p,"goal":goal});
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let current = c.call(check.clone());
        assert_eq!(current["view"]["thread"], origin);
        assert_eq!(current["view"]["objective"], "Corrige el valor");
        if current["state"] == "review" {
            break;
        }
        assert!(
            current["state"] == "running" && std::time::Instant::now() < deadline,
            "{current}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let review = c
        .call(json!({"op":"memory","project":p,"operation":{"action":"notebook","thread":origin}}));
    assert_eq!(review["active"], true, "{review}");
    let delete = json!({"op":"memory","project":p,"operation":{"action":"delete_thread","thread":origin,"confirmation":review["confirmation"],"keep":[]}});
    assert_eq!(c.call(delete)["code"], "invalid_transition");
    assert_eq!(c.call(check.clone())["view"]["thread"], origin);
    let archive = streaming::chat(
        p,
        json!({"action":"archive","thread":origin,"archived":true}),
    );
    assert_eq!(c.call(archive.clone())["code"], "invalid_transition");
    let reject = |project: &Value| json!({"op":"cycle","project":project,"operation":{"action":"reject","goal":goal}});
    denied(c, reject(p));
    authorize(c, p, "reject");
    let snapshot = c.call(check.clone());
    assert_eq!(
        snapshot["view"]["authorized"],
        json!(["cycle.show", "cycle.reject"])
    );
    let guest = goals::fresh(h, p, goal);
    assert_eq!(guest["view"]["uuid"], snapshot["view"]["uuid"]);
    assert_eq!(guest["view"]["authorized"], json!(["cycle.show"]));
    denied(c, reject(q));
    denied(
        c,
        json!({"op":"cycle","project":p,"operation":{"action":"approve","goal":goal,"token":"invalid"}}),
    );
    assert_eq!(c.call(reject(p))["type"], "accepted");
    denied(c, reject(p));
    assert_eq!(c.call(check)["state"], "rejected");
    assert_eq!(c.call(archive)["type"], "saved");
    assert_eq!(goals::fresh(h, p, goal)["view"]["actions"], json!([]));
    assert_eq!(fs::read_to_string(root.join("src/lib.rs")).unwrap(), source);
    assert!(!root.join("tests/extra.rs").exists());
    assert!(
        fs::read_to_string(root.join("tests/value.rs"))
            .unwrap()
            .contains("fn old()")
    );
}

#[test]
#[ignore = "Unix sockets and temporary profile"]
fn legacy_cycle_announcements_and_controller_permissions_match_dispatch() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(dir.path())
        .args([
            "--issue-cycle",
            "run",
            "--issue-cycle",
            "approve",
            "--issue-cycle",
            "apply",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = BufReader::new(child.stdout.take().unwrap());
    let h = Host {
        dir,
        child,
        ticket: Uuid::nil(),
    };
    for allowed in [
        &["run", "cancel", "pause", "continue", "policy", "switch"][..],
        &["approve", "reject"],
        &["apply", "reconcile_confirm"],
    ] {
        // The host issues its first proof only after binding the socket.
        let ticket = proof(&mut pipe);
        let mut c = h.raw();
        let reply = c.call(json!({
            "op": "negotiate",
            "proof": ticket,
            "requested": {
                "engine": ["workspace", "run_cycles", "decisions"],
                "permissions": {"approve": true, "apply": true}
            }
        }));
        let caps = reply["capabilities"].as_array().unwrap();
        for action in [
            "run",
            "cancel",
            "pause",
            "continue",
            "policy",
            "switch",
            "approve",
            "reject",
            "apply",
            "reconcile_confirm",
        ] {
            assert_eq!(
                caps.contains(&json!(format!("cycle.{action}"))),
                allowed.contains(&action)
            );
        }
        assert_eq!(c.call(status())["requestable"], json!([]));
    }
    let h = launch_desktop();
    let mut c = h.raw();
    c.call(json!({"op":"negotiate","proof":h.ticket,"requested":{"engine":["workspace","session_control"]}}));
    let state = c.call(status());
    let available = state["requestable"].as_array().unwrap();
    assert!(available.contains(&json!("reject")));
    assert!(!available.contains(&json!("external_chat")));
    denied(&mut c, request(&json!(Uuid::new_v4()), "external_chat"));
}

#[test]
#[ignore = "Temporary Git repository and desktop permission channel"]
fn discard_only_reviewed_worktree_changes() {
    let (h, _pipe) = renewable();
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    let file = dir.join("a file");
    git::git(dir, &["init", "-b", "main"]);
    fs::write(&file, "base").unwrap();
    git::git(dir, &["add", "."]);
    git::git(dir, &["commit", "-qm", "initial"]);
    fs::write(&file, "prepared").unwrap();
    git::git(dir, &["add", "a file"]);
    fs::write(&file, "pending").unwrap();
    let p = open(&mut c, dir);
    let review = |c: &mut Client| {
        authorize(c, &p, "git");
        let mut cmd =
            json!({"op":"git_change","project":p,"change":{"action":"discard","path":"a file"}});
        let r = c.call(cmd.clone());
        let diff = r["review"]["diff"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"));
        assert!(diff.contains("-prepared") && diff.contains("+pending"));
        cmd["confirm"] = r["review"]["confirmation"].clone();
        cmd
    };
    let cmd = review(&mut c);
    denied(&mut c, cmd.clone());
    authorize(&mut c, &p, "unstage");
    denied(&mut c, cmd.clone());
    assert_eq!(fs::read_to_string(&file).unwrap(), "pending");
    fs::write(&file, "concurrent").unwrap();
    authorize(&mut c, &p, "discard");
    assert_eq!(c.call(cmd.clone())["code"], "patch_conflict");
    denied(&mut c, cmd.clone());
    assert_eq!(fs::read_to_string(&file).unwrap(), "concurrent");
    fs::write(&file, "pending").unwrap();
    fs::write(dir.join("new"), "private").unwrap();
    git::git(dir, &["add", "new"]);
    authorize(&mut c, &p, "discard");
    assert_eq!(c.call(cmd)["code"], "patch_conflict");
    assert_eq!(fs::read_to_string(&file).unwrap(), "pending");
    let cmd = review(&mut c);
    let index = fs::read(dir.join(".git/index")).unwrap();
    let head = fs::read(dir.join(".git/refs/heads/main")).unwrap();
    authorize(&mut c, &p, "discard");
    let reply = c.call(cmd.clone());
    assert_eq!(reply["type"], "git_changed", "{reply}");
    denied(&mut c, cmd);
    assert_eq!(fs::read_to_string(&file).unwrap(), "prepared");
    assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read(dir.join(".git/refs/heads/main")).unwrap(), head);
    assert!(!dir.join(".git/index.lock").exists());
    fs::write(dir.join("new"), "changed").unwrap();
    fs::write(dir.join("untracked"), "private").unwrap();
    fs::write(&file, "linked").unwrap();
    fs::hard_link(&file, dir.join("alias")).unwrap();
    authorize(&mut c, &p, "git");
    let linked = c
        .call(json!({"op":"git_change","project":p,"change":{"action":"discard","path":"a file"}}));
    assert_eq!(linked["type"], "error");
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink("untracked", &file).unwrap();
    authorize(&mut c, &p, "git");
    for path in ["new", "untracked", "a file"] {
        let reply = c
            .call(json!({"op":"git_change","project":p,"change":{"action":"discard","path":path}}));
        assert_eq!(reply["type"], "error", "{reply}");
    }
}

#[test]
#[ignore = "Unix sockets and launcher pipes"]
fn observation_is_single_use_and_separate_from_simulation() {
    let (h, _pipe) = renewable();
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let p = open(&mut c, a.path());
    let q = open(&mut c, b.path());
    let nonce = Uuid::new_v4();
    authorize(&mut c, &p, "observe_clock");
    denied(
        &mut c,
        json!({"op":"desktop","project":p,"operation":{"action":"agent_clock","thread":Uuid::new_v4(),"key":Uuid::new_v4(),"nonce":nonce}}),
    );
    let observe = |id: &Value| json!({"op":"desktop","project":id,"operation":{"action":"observe_clock","nonce":nonce}});
    denied(&mut c, observe(&p));
    authorize(&mut c, &p, "computer_use");
    denied(&mut c, observe(&p));
    c.call(json!({"op":"release_permission"}));
    authorize(&mut c, &p, "observe_clock");
    denied(&mut c, observe(&q));
    let reply = c.call(observe(&p));
    assert_eq!(reply["type"], "clock_observation_granted", "{reply}");
    assert_eq!(reply["nonce"], json!(nonce));
    assert_eq!(reply["project"], p);
    denied(&mut c, observe(&p));
}

#[test]
#[ignore = "Unix sockets and launcher pipes"]
fn clock_interaction_requires_its_own_one_shot_grant() {
    let (h, _pipe) = renewable();
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let p = open(&mut c, a.path());
    let q = open(&mut c, b.path());
    let nonce = Uuid::new_v4();
    let test = |id: &Value| json!({"op":"desktop","project":id,"operation":{"action":"test_clock","nonce":nonce}});
    for permission in ["computer_use", "observe_clock"] {
        authorize(&mut c, &p, permission);
        denied(&mut c, test(&p));
        c.call(json!({"op":"release_permission"}));
    }
    authorize(&mut c, &p, "test_clock");
    denied(&mut c, test(&q));
    let granted = c.call(test(&p));
    assert_eq!(granted["type"], "clock_test_granted");
    assert_eq!(granted["project"], p);
    assert_eq!(granted["nonce"], json!(nonce));
    denied(&mut c, test(&p));
}

#[test]
#[ignore = "Unix sockets and launcher pipes"]
fn clock_preferences_separate_temporary_and_persistent_access() {
    let (h, _pipe) = renewable();
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let p = open(&mut c, a.path());
    let q = open(&mut c, b.path());
    let nonce = Uuid::new_v4();
    let adjust = |id: &Value, mode: &str| json!({"op":"desktop","project":id,"operation":{"action":"clock_format","mode":mode,"nonce":nonce}});
    for permission in ["computer_use", "observe_clock", "test_clock"] {
        authorize(&mut c, &p, permission);
        denied(&mut c, adjust(&p, "temporary"));
        denied(&mut c, adjust(&p, "keep24"));
        c.call(json!({"op":"release_permission"}));
    }
    for (permission, mode, other) in [
        ("temporary_clock", "temporary", "keep24"),
        ("temporary_clock", "restore", "keep12"),
        ("persist_clock", "keep24", "temporary"),
        ("persist_clock", "keep12", "restore"),
    ] {
        authorize(&mut c, &p, permission);
        denied(&mut c, adjust(&q, mode));
        denied(&mut c, adjust(&p, other));
        let granted = c.call(adjust(&p, mode));
        assert_eq!(granted["type"], "clock_format_granted", "{granted}");
        assert_eq!(granted["mode"], mode);
        assert_eq!(granted["nonce"], json!(nonce));
        denied(&mut c, adjust(&p, mode));
    }
}

#[test]
#[ignore = "Unix sockets and simulated provider CLI"]
fn clock_turn_requires_clean_context_and_does_not_survive_revocation() {
    use streaming::{chat, watch};
    let (h, _pipe) = renewable();
    let mut c = h.raw();
    let mut handshake = hello(Some(h.ticket));
    handshake["requested"]["engine"]
        .as_array_mut()
        .unwrap()
        .push(json!("memory"));
    c.call(handshake);
    let repo = tempfile::tempdir().unwrap();
    let p = open(&mut c, repo.path());
    install(
        h.dir.path(),
        "codex",
        r#"#!/bin/sh
echo '{"type":"item.completed","item":{"type":"agent_message","id":"a","text":"LEGION_OBSERVE_CLOCK"}}'
echo '{"type":"turn.completed"}'
"#,
    );
    let t = c.call(chat(&p, json!({"action":"create","title":"clock"})))["thread"].clone();
    let send = |key| json!({"action":"send_provider","target":{"provider":"codex","model":"test","effort":"low"},"text":"/computer comprobar Reloj","history":false,"key":key,"thread":t});
    for extra in [
        json!({"history":true}),
        json!({"context":{"attachments":["README"],"files":[{"path":"README","text":"test"}]}}),
        json!({"context":{"selected":[Uuid::new_v4()]}}),
        json!({"context":{"recall":"test"}}),
    ] {
        for preview in [true, false] {
            let mut op = send(Uuid::new_v4());
            op["preview"] = json!(preview);
            for (k, v) in extra.as_object().unwrap() {
                op[k] = v.clone();
            }
            if !preview {
                authorize(&mut c, &p, "external_chat");
            }
            let reply = c.call(chat(&p, op));
            assert_eq!(reply["code"], "invalid_request", "{reply}");
        }
    }
    let mut cursor = 0;
    for revoke in [true, false] {
        let key = Uuid::new_v4();
        authorize(&mut c, &p, "external_chat");
        let sent = c.call(chat(&p, send(key)));
        assert_eq!(sent["type"], "chat_accepted", "{sent}");
        let mut frame = c.call(watch(&p, &t, cursor));
        let mut completed = false;
        while matches!(frame["type"].as_str(), Some("chat_event" | "chat_pending")) {
            if frame["type"] == "chat_event" {
                cursor = frame["seq"].as_u64().unwrap();
                completed = frame["body"]["kind"] == "completed";
            }
            frame = c.read();
        }
        assert!(completed && frame["type"] == "end", "{frame}");
        if revoke {
            c.call(json!({"op":"revoke_permission"}));
        }
        authorize(&mut c, &p, "observe_clock");
        let probe = json!({"op":"desktop","project":p,"operation":{"action":"agent_clock","thread":t,"key":key,"nonce":Uuid::new_v4()}});
        if revoke {
            denied(&mut c, probe);
        } else {
            let reply = c.call(probe.clone());
            assert_eq!(reply["type"], "clock_observation_granted", "{reply}");
            authorize(&mut c, &p, "observe_clock");
            denied(&mut c, probe);
        }
    }
}

#[test]
#[ignore = "Unix sockets and real idle deadline"]
fn launcher_keeps_reconnect_window_but_exit_releases_profile() {
    let (mut h, mut pipe) = renewable();
    std::thread::sleep(Duration::from_millis(2500));
    let mut c = h.raw();
    assert_eq!(c.call(hello(Some(h.ticket)))["pid"], h.child.id());
    drop(c);
    std::thread::sleep(Duration::from_millis(2500));
    let next = renew(&mut h, &mut pipe);
    let mut owner = h.raw();
    assert_eq!(owner.call(hello(Some(next)))["pid"], h.child.id());
    drop(owner);
    drop(h.child.stdin.take());
    for _ in 0..60 {
        if let Some(status) = h.child.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("desktop helper retained the profile after launcher exit")
}
