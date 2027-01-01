use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use rustix::process::{Pid, test_kill_process};
use std::{fs, os::unix::fs::PermissionsExt, time::Instant};

fn setup() -> (Host, Client, Client, Value, Value) {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_legion-host"));
    cmd.arg("--profile")
        .arg(dir.path())
        .env("HOME", dir.path())
        .env("LEGION_TEST_SECRET", "hidden");
    for name in ["alpha", "beta"] {
        let path = dir.path().join(name);
        fs::create_dir(&path).unwrap();
        cmd.arg("--issue-terminal").arg(path);
    }
    let mut child = cmd.stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let h = Host {
        dir,
        child,
        ticket: Uuid::nil(),
    };
    let mut connect = |name: &str| {
        let proof = lines.next().unwrap().unwrap();
        let mut c = h.raw();
        let ready=c.call(json!({"op":"negotiate","requested":{"engine":["workspace","terminal","files","git","run_cycles"],"permissions":{"apply":true}},"proof":proof}));
        assert_eq!(ready["granted"]["engine"], json!(["workspace", "terminal"]));
        assert_eq!(ready["granted"]["permissions"]["apply"], false);
        let p =
            c.call(json!({"op":"project_open","root":h.dir.path().join(name)}))["project"].clone();
        assert!(p.is_string());
        (c, p)
    };
    let (a, pa) = connect("alpha");
    let (b, pb) = connect("beta");
    (h, a, b, pa, pb)
}
fn op(p: &Value, operation: Value) -> Value {
    json!({"op":"terminal","project":p,"operation":operation})
}
pub(super) fn open(p: &Value) -> Value {
    op(
        p,
        json!({"action":"open","shell":"/bin/sh","rows":24,"cols":80}),
    )
}
pub(super) fn action(p: &Value, id: &Value, name: &str) -> Value {
    op(p, json!({"action":name,"id":id}))
}
pub(super) fn send_input(c: &mut Client, p: &Value, id: &Value, s: &str) {
    let reply = c.call(op(
        p,
        json!({"action":"write","id":id,"bytes":STANDARD.encode(s)}),
    ));
    assert_eq!(reply["type"], "terminal_ack", "{reply}");
}
pub(super) fn until(c: &mut Client, p: &Value, id: &Value, needle: &str) -> String {
    let start = Instant::now();
    let mut output = Vec::new();
    loop {
        let data = c.call(action(p, id, "read"));
        assert_eq!(data["type"], "terminal_data", "{data}");
        output.extend(STANDARD.decode(data["bytes"].as_str().unwrap()).unwrap());
        let s = String::from_utf8_lossy(&output);
        if s.contains(needle) {
            return s.into_owned();
        }
        assert!(start.elapsed() < Duration::from_secs(4), "{s:?}");
    }
}
#[track_caller]
fn gone(pid: i64) {
    let pid = Pid::from_raw(pid as i32).unwrap();
    for _ in 0..150 {
        if test_kill_process(pid).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("process still alive {pid:?}");
}
#[test]
#[ignore = "Requiere PTY y sockets Unix"]
fn terminal_permissions_resize_and_project_isolation() {
    let (h, mut a, mut b, pa, pb) = setup();
    assert_eq!(h.connect().call(open(&pa))["code"], "permission_denied");
    assert_eq!(a.call(open(&pb))["code"], "permission_denied");
    let mut invalid = open(&pa);
    invalid["operation"]["shell"] = json!("/usr/bin/touch");
    assert_eq!(a.call(invalid)["code"], "invalid_request");
    let first = a.call(open(&pa));
    assert_eq!(first["type"], "terminal_opened", "{first}");
    let x = &first["id"];
    let y = b.call(open(&pb))["id"].clone();
    assert_ne!(*x, y);
    assert_eq!(
        a.call(action(&pa, &y, "close"))["code"],
        "permission_denied"
    );
    assert_eq!(a.call(action(&pb, x, "read"))["code"], "permission_denied");
    assert_eq!(
        a.call(op(
            &pa,
            json!({"action":"resize","id":x,"rows":41,"cols":119})
        ))["type"],
        "terminal_ack"
    );
    send_input(
        &mut a,
        &pa,
        x,
        "pwd; test -t 0 && stty size; echo check-$LEGION_TEST_SECRET-end\n",
    );
    let text = until(&mut a, &pa, x, "check--end");
    assert!(
        text.contains("/alpha") && text.contains("41 119"),
        "{text:?}"
    );
    assert_eq!(a.call(action(&pa, x, "close"))["type"], "terminal_ack");
    gone(first["pid"].as_i64().unwrap());
    assert_eq!(a.call(open(&pa))["code"], "permission_denied");
    send_input(&mut b, &pb, &y, "pwd\n");
    until(&mut b, &pb, &y, "/beta");
}
#[test]
#[ignore = "Requiere PTY y sockets Unix"]
fn foreground_interrupt_and_disconnect_reap_jobs() {
    let (_h, mut a, _b, p, _) = setup();
    let started = a.call(open(&p));
    let id = &started["id"];
    send_input(&mut a, &p, id, "PS1=ready-$$; sleep 45\n");
    let job = |a: &mut Client| {
        for _ in 0..60 {
            let reply = a.call(action(&p, id, "processes"));
            if let Some(pid) = reply["processes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["pid"] != started["pid"])
            {
                return pid["pid"].as_i64().unwrap();
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("no job {:?}", a.call(action(&p, id, "processes")));
    };
    let pid = job(&mut a);
    assert_eq!(a.call(action(&p, id, "interrupt"))["type"], "terminal_ack");
    gone(pid);
    until(&mut a, &p, id, &format!("ready-{}", started["pid"]));
    send_input(&mut a, &p, id, "sleep 45 & echo b''g-$!\n");
    until(&mut a, &p, id, "bg-");
    let bg = job(&mut a);
    drop(a);
    gone(bg);
    gone(started["pid"].as_i64().unwrap());
}
#[test]
#[ignore = "Requiere PTY y sockets Unix"]
fn exit_drains_bounded_binary_output() {
    let (_h, mut a, _b, p, _) = setup();
    let id = a.call(open(&p))["id"].clone();
    send_input(&mut a, &p, &id, "head -c 200000 /dev/zero; exit 7\n");
    let mut count = 0;
    for _ in 0..500 {
        let reply = a.call(action(&p, &id, "read"));
        let chunk = STANDARD.decode(reply["bytes"].as_str().unwrap()).unwrap();
        assert!(chunk.len() <= legion_protocol::terminal::CHUNK);
        count += chunk.iter().filter(|b| **b == 0).count();
        if let Some(exit) = reply["exit"].as_u64() {
            assert_eq!(exit, 7);
            assert_eq!(count, 200000);
            return;
        }
    }
    panic!("missing exit");
}

#[test]
#[ignore = "Requiere PTY y sockets Unix"]
fn stop_job_checks_membership_and_keeps_both_shells_alive() {
    let (_h, mut a, mut b, pa, pb) = setup();
    let x = a.call(open(&pa));
    let y = b.call(open(&pb));
    let id = &x["id"];
    send_input(&mut a, &pa, id, "sleep 45 & echo ch''ild-$!\n");
    until(&mut a, &pa, id, "child-");
    let list = a.call(action(&pa, id, "processes"));
    let job = list["processes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["pid"] != x["pid"])
        .unwrap();
    let stop = |id: &Value, group: &Value| json!({"action":"stop_job","id":id,"group":group});
    assert_eq!(
        b.call(op(&pb, stop(&y["id"], &job["group"])))["code"],
        "permission_denied"
    );
    assert_eq!(
        a.call(op(&pa, stop(id, &x["pid"])))["code"],
        "permission_denied"
    );
    assert_eq!(
        a.call(op(&pa, stop(id, &job["group"])))["type"],
        "terminal_ack"
    );
    gone(job["pid"].as_i64().unwrap());
    for (client, p, id, dir) in [
        (&mut a, &pa, id, "/alpha"),
        (&mut b, &pb, &y["id"], "/beta"),
    ] {
        send_input(client, p, id, "pwd\n");
        until(client, p, id, dir);
        client.call(action(p, id, "close"));
    }
}

#[test]
#[ignore = "Git worktrees and local PTY"]
fn linked_worktree_terminal_reports_own_branch() {
    let (h, mut a, _, pa, _) = setup();
    let main = h.dir.path().join("beta");
    super::git::git(&main, &["init", "-b", "main"]);
    super::git::git(&main, &["commit", "--allow-empty", "-m", "base"]);
    super::git::git(&main, &["worktree", "add", "-b", "linked", "../alpha"]);
    let opened = a.call(open(&pa));
    assert_eq!(opened["branch"], "linked", "{opened}");
    a.call(action(&pa, &opened["id"], "close"));
}
