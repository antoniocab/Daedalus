use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

fn setup(flag: &str, cap: &str) -> (Host, Client, Value) {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let root = dir.path().join("alpha");
    fs::create_dir(&root).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(dir.path())
        .arg(flag)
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
    let negotiate = json!({"op":"negotiate","requested":{"engine":["workspace","chat","terminal","files","git"],"desktop":["open_external","reveal","computer_use"],"permissions":{"approve":true,"publish":true}},"proof":h.ticket});
    let ready = c.call(negotiate.clone());
    assert_eq!(ready["granted"]["desktop"], json!([cap]));
    assert_eq!(ready["granted"]["permissions"]["approve"], false);
    assert_eq!(ready["granted"]["permissions"]["publish"], false);
    assert_eq!(h.raw().call(negotiate)["code"], "permission_denied");
    let p = c.call(json!({"op":"project_open","root":root}))["project"].clone();
    assert!(p.is_string());
    (h, c, p)
}
fn op(p: &Value, body: Value) -> Value {
    json!({"op":"desktop","project":p,"operation":body})
}
pub(super) fn request(p: &Value, scenario: &str, limit: u8) -> Value {
    op(
        p,
        json!({"action":"request","scenario":scenario,"limit":limit,"seconds":120}),
    )
}
pub(super) fn control(p: &Value, id: &Value, command: &str) -> Value {
    op(p, json!({"action":"control","id":id,"command":command}))
}
#[test]
#[ignore = "Sockets locales, sin GUI"]
fn file_grants_are_separate_one_shot_and_confined() {
    for (flag, cap, other) in [
        ("--issue-open", "open_external", "reveal"),
        ("--issue-reveal", "reveal", "open_external"),
    ] {
        let (h, mut c, p) = setup(flag, cap);
        let root = h.dir.path().join("alpha");
        fs::write(root.join("a file 🐐"), "demo").unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        symlink("sub", root.join("link")).unwrap();
        symlink("a file 🐐", root.join("alias")).unwrap();
        let target = |path: &str| op(&p, json!({"action":cap,"path":path}));
        assert_eq!(
            c.call(op(&p, json!({"action":other,"path":"a file 🐐"})))["code"],
            "permission_denied"
        );
        assert_eq!(
            c.call(request(&p, "clock", 20))["code"],
            "permission_denied"
        );
        let foreign = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
        assert_eq!(
            c.call(op(&foreign, json!({"action":cap,"path":"alpha/a file 🐐"})))["code"],
            "permission_denied"
        );
        for bad in [
            "../alpha/a file 🐐",
            "alias",
            "link",
            "/etc/passwd",
            "sub/../a file 🐐",
            ".git/config",
        ] {
            assert_eq!(c.call(target(bad))["type"], "error", "{bad}");
        }
        if cap == "open_external" {
            fs::write(root.join("active.command"), "fixture").unwrap();
            assert_eq!(
                c.call(target("active.command"))["code"],
                "permission_denied"
            );
        }
        let path = if cap == "reveal" {
            "sub"
        } else {
            "a file 🐐"
        };
        let resolved = c.call(target(path));
        assert_eq!(resolved["type"], "desktop_target", "{resolved}");
        assert_eq!(resolved["path"], path);
        assert_eq!(c.call(target(path))["code"], "permission_denied");
    }
}
#[test]
#[ignore = "Sockets locales, sin GUI"]
fn deny_does_nothing_and_chat_still_works() {
    let (h, mut c, p) = setup("--issue-simulation", "computer_use");
    assert_eq!(
        c.call(op(
            &p,
            json!({"action":"test_clock","nonce":Uuid::new_v4()})
        ))["code"],
        "permission_denied"
    );
    assert_eq!(
        c.call(op(
            &p,
            json!({"action":"observe_clock","nonce":Uuid::new_v4()})
        ))["code"],
        "permission_denied"
    );
    let req = request(&p, "clock", 20);
    assert_eq!(h.connect().call(req.clone())["code"], "permission_denied");
    let pending = c.call(req.clone());
    let id = &pending["report"]["id"];
    assert_eq!(pending["report"]["state"], "pending", "{pending}");
    assert_eq!(
        c.call(control(&p, id, "next"))["code"],
        "invalid_transition"
    );
    let denied = c.call(control(&p, id, "deny"));
    assert_eq!(denied["report"]["state"], "denied");
    assert_eq!(denied["report"]["steps"], json!([]));
    assert_eq!(c.call(control(&p, id, "allow"))["code"], "not_active");
    assert_eq!(c.call(req)["code"], "permission_denied");
    assert!(
        c.call(json!({"op":"chat","project":p,"operation":{"action":"create","title":"Después"}}))
            ["thread"]
            .is_string()
    );
}

#[test]
#[ignore = "Sockets locales, sin GUI"]
fn simulations_verify_evidence_and_stop_at_boundaries() {
    for (scenario, limit, state, observed, count) in [
        ("clock", 20, "passed", Some("01:05"), 4),
        ("broken_clock", 20, "failed", Some("01:5"), 4),
        ("temporary24h", 20, "passed", Some("24h"), 6),
        ("clock", 1, "exhausted", None, 1),
        ("temporary24h", 5, "exhausted", None, 2),
        ("lost_focus", 20, "lost_focus", None, 1),
        ("credentials", 20, "needs_user", None, 1),
        ("unreadable", 20, "unverified", None, 4),
    ] {
        let (_h, mut c, p) = setup("--issue-simulation", "computer_use");
        let id = c.call(request(&p, scenario, limit))["report"]["id"].clone();
        assert_eq!(
            c.call(control(&p, &json!(Uuid::new_v4()), "allow"))["code"],
            "permission_denied"
        );
        for cmd in ["allow", "pause", "resume"] {
            assert_eq!(c.call(control(&p, &id, cmd))["report"]["steps"], json!([]));
        }
        let mut r = Value::Null;
        for _ in 0..=limit {
            r = c.call(control(&p, &id, "next"))["report"].clone();
            if r["state"] != "active" {
                break;
            }
        }
        assert_eq!(r["state"], state, "{scenario} {r}");
        assert_eq!(r["steps"].as_array().unwrap().len(), count);
        assert_eq!(r["observed"], json!(observed));
        assert_eq!(r["restore_pending"], false);
        assert_eq!(c.call(control(&p, &id, "next"))["code"], "not_active");
    }
}
