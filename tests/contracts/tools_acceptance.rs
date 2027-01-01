//! D-021.6. Exercise real host/CLI binaries under a calibrated macOS IP guard.
//! No external accounts, endpoints or GUI interactions.
use super::*;
use std::{
    fs,
    net::TcpListener,
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    thread,
};
use streaming::{chat, watch};

struct Guard {
    receiver: TcpListener,
    restored: bool,
}
impl Guard {
    fn command(&self, program: &Path) -> Command {
        let port = self.receiver.local_addr().unwrap().port();
        let mut policy = String::from(
            "(version 1)(allow default)(deny network-outbound (remote ip \"*:*\") (with send-signal SIGKILL))",
        );
        if self.restored {
            policy.push_str(&format!(
                "(allow network-outbound (remote ip \"localhost:{port}\"))"
            ));
        }
        let mut cmd = Command::new("/usr/bin/sandbox-exec");
        cmd.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "en_US.UTF-8")
            .arg("-p")
            .arg(policy)
            .arg(program);
        for key in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            cmd.env(key, format!("http://127.0.0.1:{port}"));
        }
        cmd
    }
    fn calibrate(&self) {
        let probe = self
            .command(Path::new("/usr/bin/nc"))
            .args([
                "-z",
                "-w",
                "1",
                "127.0.0.1",
                &self.receiver.local_addr().unwrap().port().to_string(),
            ])
            .output()
            .unwrap();
        if self.restored {
            assert!(probe.status.success(), "{probe:?}");
            drop(self.receiver.accept().expect("positive control missing"));
        } else {
            assert_eq!(probe.status.signal(), Some(9), "{probe:?}");
        }
        self.silent();
    }
    fn silent(&self) {
        assert_eq!(
            self.receiver.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "unexpected connection to test proxy"
        );
    }
    fn launch(&self, path: &Path) -> (Child, Vec<Uuid>) {
        let mut cmd = self.command(Path::new(env!("CARGO_BIN_EXE_legion-host")));
        cmd.env("HOME", path)
            .env("TMPDIR", path)
            .arg("--profile")
            .arg(path)
            .args(["--cabra-delay-ms", "200"]);
        let flags = [
            ("edit", "alpha"),
            ("git", "alpha"),
            ("git", "beta"),
            ("terminal", "beta"),
            ("simulation", "alpha"),
        ];
        for (flag, name) in flags {
            cmd.arg(format!("--issue-{flag}")).arg(path.join(name));
        }
        let mut child = cmd.stdout(Stdio::piped()).spawn().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let tickets: Vec<Uuid> = lines
            .take(flags.len())
            .map(|s| s.unwrap().parse().unwrap())
            .collect();
        assert_eq!(tickets.len(), flags.len());
        (child, tickets)
    }
    fn goals(&self, h: &Host, name: &str, args: &[&str]) -> Value {
        let dir = h.dir.path();
        let path = Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion");
        let o = self
            .command(&path)
            .env("HOME", dir)
            .env("TMPDIR", dir)
            .arg("--host-profile")
            .arg(dir)
            .arg("--project")
            .arg(dir.join(name))
            .arg("goal")
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{o:?}");
        serde_json::from_slice(&o.stdout).unwrap()
    }
}
fn connect(h: &Host, proof: Option<Uuid>) -> Client {
    let mut c = h.raw();
    let ready=c.call(json!({"op":"negotiate","proof":proof,"requested":{"engine":["workspace","chat","git","terminal","files","file_write","git_stage","git_unstage"],"desktop":["computer_use"],"permissions":{"approve":true,"apply":true,"commit":true,"publish":true}}}));
    assert_eq!(ready["type"], "ready", "{ready}");
    for key in ["approve", "apply", "commit", "publish"] {
        assert_eq!(ready["granted"]["permissions"][key], false);
    }
    c
}
fn project(h: &Host, c: &mut Client, name: &str) -> Value {
    let p = c.call(json!({"op":"project_open","root":h.dir.path().join(name)}))["project"].clone();
    assert!(p.is_string());
    p
}
fn draft(c: &mut Client, p: &Value, marker: &str) -> Value {
    let t = c.call(chat(p, json!({"action":"create","title":"same"})))["thread"].clone();
    assert_eq!(
        c.call(chat(
            p,
            json!({"action":"draft","thread":t,"text":marker,"attachments":["README"]})
        ))["type"],
        "saved"
    );
    t
}
fn check_draft(c: &mut Client, p: &Value, t: &Value, marker: &str) {
    let info = c.call(chat(p, json!({"action":"info","thread":t})));
    assert_eq!(info["text"], marker);
    assert_eq!(info["attachments"], json!(["README"]));
}

// Inspect only after the owner has exited. New storage needs explicit review.
fn check_storage(profile: &Path) {
    let db = rusqlite::Connection::open_with_flags(
        profile.join("legion.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let mut stmt=db.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT GLOB 'sqlite_*' ORDER BY name").unwrap();
    let tables = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        tables,
        [
            "chat_events",
            "chat_sessions",
            "cycle_checkpoints",
            "cycle_intents",
            "cycle_time",
            "delegation_policy",
            "effort_settings",
            "events",
            "evidence",
            "fact_threads",
            "facts",
            "facts_search",
            "facts_search_config",
            "facts_search_data",
            "facts_search_docsize",
            "facts_search_idx",
            "goal_links",
            "goals",
            "project_settings",
            "projects",
            "quota_cooldown",
            "quota_pools",
            "quota_schedule",
            "quota_seen",
            "runtime_identity",
            "runtime_instances",
            "runtime_profiles",
            "usage_cache"
        ]
    );
    // Migration 012 links facts to threads without copying message content.
    let provenance = db.prepare("SELECT * FROM fact_threads").unwrap();
    assert_eq!(provenance.column_names(), ["project", "fact", "thread"]);
    // Only the two local IDs and the portable goal/thread references belong
    // here. No duplicate prompts, provider settings, permissions or receipts.
    let mut links = db
        .prepare("SELECT * FROM goal_links ORDER BY goal")
        .unwrap();
    assert_eq!(links.column_names(), ["goal", "project", "uuid", "thread"]);
    let mut rows = links.query([]).unwrap();
    let mut seen = std::collections::HashSet::new();
    while let Some(row) = rows.next().unwrap() {
        let project = row.get::<_, String>(1).unwrap().parse::<Uuid>().unwrap();
        let uuid = row.get::<_, String>(2).unwrap().parse::<Uuid>().unwrap();
        assert!(!project.is_nil() && !uuid.is_nil() && seen.insert(uuid));
        assert!(row.get::<_, Option<String>>(3).unwrap().is_none());
    }
    assert_eq!(seen.len(), 2);
    assert!(
        !db.prepare("PRAGMA foreign_key_check")
            .unwrap()
            .exists([])
            .unwrap()
    );
    for entry in fs::read_dir(profile).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(
            matches!(
                name.to_str().unwrap(),
                "alpha"
                    | "beta"
                    | ".bash_history"
                    | "host.sock"
                    | ".legion-host-db"
                    | "legion.sqlite3"
                    | "legion.sqlite3-legion.lock"
                    | "diagnostics.sqlite3-legion.lock"
                    | "legion.sqlite3-wal"
                    | "legion.sqlite3-shm"
                    | "legion.sqlite3-journal"
            ),
            "unexpected profile entry {name:?}"
        );
    }
}

#[test]
#[ignore = "macOS sandbox, local proxy control, PTY, Git and both binaries"]
fn tools_acceptance_two_projects_crash_and_recovery() {
    let mut guard = Guard {
        receiver: TcpListener::bind("127.0.0.1:0").unwrap(),
        restored: false,
    };
    guard.receiver.set_nonblocking(true).unwrap();
    guard.calibrate();
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    for name in ["alpha", "beta"] {
        let root = dir.path().join(name);
        fs::create_dir(&root).unwrap();
        git::git(&root, &["init", "-b", name]);
        fs::write(root.join("README"), name).unwrap();
        git::git(&root, &["add", "README"]);
    }
    let (child, keys) = guard.launch(dir.path());
    let mut h = Host {
        dir,
        child,
        ticket: keys[0],
    };
    let mut a = connect(&h, Some(keys[0]));
    let mut b = connect(&h, Some(keys[3]));
    let pa = project(&h, &mut a, "alpha");
    let pb = project(&h, &mut b, "beta");
    assert_ne!(pa, pb);
    assert_eq!(project(&h, &mut b, "alpha"), pa);
    let ta = draft(&mut a, &pa, "draft-A");
    let tb = draft(&mut b, &pb, "draft-B");
    assert_eq!(
        b.call(chat(&pb, json!({"action":"info","thread":ta})))["code"],
        "unknown_thread"
    );
    for name in ["alpha", "beta"] {
        let goal = guard.goals(&h, name, &["add", name, "--key", "same"]);
        assert_eq!(goal["objective"], name);
    }
    let mut ga = connect(&h, Some(keys[1]));
    let mut gb = connect(&h, Some(keys[2]));
    assert_eq!(ga.call(git::status(&pb))["code"], "permission_denied");
    assert_eq!(gb.call(git::status(&pb))["branch"], "beta");
    assert_eq!(ga.call(git::status(&pa))["branch"], "alpha");
    let rev = a.call(files::read(&pa, "README"))["revision"].clone();
    assert!(rev.is_string());
    assert_eq!(a.call(files::save(&pb, &rev))["code"], "permission_denied");
    assert_eq!(b.call(terminal::open(&pa))["code"], "permission_denied");
    let tty = b.call(terminal::open(&pb));
    assert_eq!(tty["branch"], "beta", "{tty}");
    let id = &tty["id"];
    terminal::send_input(&mut b, &pb, id, "pwd; cat README; echo do''ne-B\n");
    let text = terminal::until(&mut b, &pb, id, "done-B");
    assert!(
        text.contains("/beta") && text.contains("betadone-B"),
        "{text:?}"
    );
    let mut sim = connect(&h, Some(keys[4]));
    let session = sim.call(desktop::request(&pa, "clock", 20))["report"]["id"].clone();
    let denied = sim.call(desktop::control(&pa, &session, "deny"));
    assert_eq!(denied["report"]["steps"], json!([]));
    let file = h.dir.path().join("alpha/README");
    fs::write(&file, "external").unwrap();
    assert_eq!(a.call(files::save(&pa, &rev))["code"], "patch_conflict");
    assert_eq!(fs::read_to_string(&file).unwrap(), "external");
    let rev = a.call(files::read(&pa, "README"))["revision"].clone();
    assert_eq!(a.call(files::save(&pa, &rev))["type"], "file_saved");
    for (side, marker) in [("staged", "+alpha"), ("worktree", "+edited")] {
        let d = ga.call(git::diff(&pa, "README", side));
        assert!(
            d["patch"].as_str().is_some_and(|s| s.contains(marker)),
            "{d}"
        );
    }
    assert_eq!(
        fs::read_to_string(h.dir.path().join("beta/README")).unwrap(),
        "beta"
    );
    check_draft(&mut a, &pa, &ta, "draft-A");
    drop(a);
    terminal::send_input(&mut b, &pb, id, "echo al''ive-B\n");
    terminal::until(&mut b, &pb, id, "alive-B");
    assert_eq!(
        b.call(terminal::action(&pb, id, "close"))["type"],
        "terminal_ack"
    );
    let run = b.call(chat(&pb, json!({"action":"create","title":"Cabra"})))["thread"].clone();
    let send = chat(
        &pb,
        json!({"action":"send_local","thread":run,"key":Uuid::new_v4(),"text":"x".repeat(2048)}),
    );
    assert_eq!(b.call(send.clone())["duplicate"], false);
    assert_eq!(b.call(watch(&pb, &run, 2))["body"]["kind"], "delta");
    guard.silent();
    assert!(h.child.try_wait().unwrap().is_none());
    h.child.kill().unwrap();
    assert_eq!(h.child.wait().unwrap().signal(), Some(9));
    check_storage(h.dir.path());
    drop((b, ga, gb, sim));
    guard.restored = true;
    guard.calibrate();
    let (child, _) = guard.launch(h.dir.path());
    h.child = child;
    let mut c = connect(&h, None);
    assert_eq!(project(&h, &mut c, "alpha"), pa);
    assert_eq!(project(&h, &mut c, "beta"), pb);
    let mut event = c.call(watch(&pb, &run, 3));
    while event["body"]["kind"] == "delta" {
        event = c.read();
    }
    assert_eq!(event["body"]["kind"], "interrupted");
    assert_eq!(c.read()["type"], "end");
    assert_eq!(c.call(send)["duplicate"], true);
    assert_eq!(
        h.raw()
            .call(json!({"op":"negotiate","requested":{"engine":["files"]},"proof":keys[0]}))["code"],
        "permission_denied"
    );
    check_draft(&mut c, &pa, &ta, "draft-A");
    check_draft(&mut c, &pb, &tb, "draft-B");
    for name in ["alpha", "beta"] {
        let goals = guard.goals(&h, name, &["list"]);
        assert_eq!(goals.as_array().unwrap().len(), 1);
        assert_eq!(goals[0]["objective"], name);
    }
    let new = chat(
        &pb,
        json!({"action":"send_local","thread":run,"key":Uuid::new_v4(),"text":"recovered"}),
    );
    assert_eq!(c.call(new)["duplicate"], false);
    let mut frame = c.call(watch(&pb, &run, event["seq"].as_u64().unwrap()));
    while matches!(
        frame["body"]["kind"].as_str(),
        Some("user" | "recall" | "delta")
    ) {
        frame = c.read();
    }
    assert_eq!(frame["body"]["kind"], "completed");
    assert_eq!(c.read()["type"], "end");
    thread::sleep(Duration::from_secs(1));
    assert!(h.child.try_wait().unwrap().is_none());
    guard.silent();
    h.child.kill().unwrap();
    h.child.wait().unwrap();
    check_storage(h.dir.path());
}
