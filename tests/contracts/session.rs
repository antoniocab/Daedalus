use super::*;
use std::fs;
mod dynamic;
mod goals;

fn launch_desktop() -> Host {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    launch_at(dir)
}
fn launch_at(dir: tempfile::TempDir) -> Host {
    launch_scheduled(dir, None)
}

fn launch_scheduled(dir: tempfile::TempDir, root: Option<&Path>) -> Host {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_legion-host"));
    if let Some(path) = root {
        cmd.arg("--quota-root").arg(path);
    }
    let mut child = cmd
        .arg("--profile")
        .arg(dir.path())
        .args(["--issue-desktop", "--cabra-delay-ms", "100"])
        .env("HOME", dir.path())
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
    Host { dir, child, ticket }
}
fn hello(key: Option<Uuid>) -> Value {
    json!({"op":"negotiate","proof":key,"requested":{"engine":["workspace","chat","session_control","git","decisions"],"permissions":{"approve":true,"apply":true,"commit":true,"publish":true}}})
}
fn open(c: &mut Client, path: &Path) -> Value {
    c.call(json!({"op":"project_open","root":path}))["project"].clone()
}
fn request(p: &Value, op: &str) -> Value {
    json!({"op":"request_permission","project":p,"permission":op})
}
fn status() -> Value {
    json!({"op":"session_status"})
}
fn denied(c: &mut Client, cmd: Value) {
    assert_eq!(c.call(cmd)["code"], "permission_denied");
}

#[test]
#[ignore = "Unix sockets and temporary Git repository"]
fn controller_scopes_revokes_and_consumes_each_grant() {
    let h = launch_desktop();
    let repo = h.dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-b", "main"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "test@example.invalid"],
    ] {
        git::git(&repo, args);
    }
    fs::write(repo.join("a"), "local").unwrap();
    git::git(&repo, &["add", "a"]);
    let mut c = h.raw();
    let ready = c.call(hello(Some(h.ticket)));
    assert_eq!(ready["pid"], h.child.id());
    denied(&mut h.raw(), hello(Some(h.ticket)));
    let p = open(&mut c, &repo);
    let q = open(&mut c, h.dir.path());
    let mut guest = h.raw();
    guest.call(hello(None));
    let commit = |project: &Value| json!({"op":"git_change","project":project,"change":{"action":"commit","message":"local"}});
    let publish =
        json!({"op":"git_change","project":p,"change":{"action":"publish"},"confirm":"none"});
    let cycle = |action: &str| json!({"op":"cycle","project":p,"operation":{"action":action,"goal":1,"token":"invalid"}});
    for action in ["approve", "apply", "commit", "publish"] {
        denied(&mut guest, request(&p, action));
        assert_eq!(c.call(request(&p, action))["active"]["permission"], action);
        assert!(guest.call(status())["active"].is_null());
        assert!(c.call(json!({"op":"revoke_permission"}))["active"].is_null());
    }
    denied(&mut guest, json!({"op":"background","enabled":true}));
    for cmd in [
        cycle("approve"),
        cycle("apply"),
        commit(&p),
        publish.clone(),
    ] {
        denied(&mut guest, cmd.clone());
        denied(&mut c, cmd);
    }
    c.call(request(&p, "approve"));
    denied(&mut c, cycle("apply"));
    assert_ne!(c.call(cycle("approve"))["code"], "permission_denied");
    denied(&mut c, cycle("approve"));
    c.call(request(&p, "commit"));
    denied(&mut c, commit(&q));
    denied(&mut c, publish);
    let mut cmd = commit(&p);
    let preview = c.call(cmd.clone());
    assert_eq!(preview["type"], "git_review", "{preview}");
    cmd["confirm"] = preview["review"]["confirmation"].clone();
    denied(&mut guest, cmd.clone());
    assert_eq!(c.call(cmd.clone())["type"], "git_changed");
    denied(&mut c, cmd);
    let g = c.call(json!({"op":"goal_create","project":p,"objective":"demo","key":"demo"}))["goal"]
        .clone();
    let lookup = |project: &Value| json!({"op":"goal_status","project":project,"goal":g});
    assert_eq!(c.call(lookup(&q))["code"], "unknown_task");
    let info = c.call(lookup(&p));
    assert_eq!(info["waiting"], "queued", "{info}");
    assert_eq!(info["last_seq"], 1);
    c.call(json!({"op":"goal_change","project":p,"goal":g,"action":"pause"}));
    assert_eq!(c.call(lookup(&p))["waiting"], "paused");
}

#[test]
#[ignore = "Unix socket, local Cabra only"]
fn background_reconnect_keeps_cursor_but_loses_authority() {
    use streaming::{chat, watch};
    let h = launch_desktop();
    let dir = tempfile::tempdir().unwrap();
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let p = open(&mut c, dir.path());
    assert_eq!(c.call(status())["background"], false);
    assert_eq!(
        c.call(json!({"op":"background","enabled":true}))["background"],
        true
    );
    assert_eq!(c.call(request(&p, "apply"))["active"]["project"], p);
    let t = c.call(chat(&p, json!({"action":"create","title":"demo"})))["thread"].clone();
    let send = chat(
        &p,
        json!({"action":"send_local","thread":t,"key":Uuid::new_v4(),"text":"abc".repeat(256)}),
    );
    assert_eq!(c.call(send.clone())["duplicate"], false);
    let last = c.call(watch(&p, &t, 0))["seq"].as_u64().unwrap();
    drop(c);
    std::thread::sleep(Duration::from_secs(3));
    let mut again = h.raw();
    assert_eq!(again.call(hello(None))["pid"], h.child.id());
    let state = again.call(status());
    assert!(state["active"].is_null());
    assert_eq!(state["background"], true);
    denied(&mut again, request(&p, "apply"));
    let mut frame = again.call(watch(&p, &t, last));
    let mut seq = last;
    let mut completed = 0;
    while frame["type"] == "chat_event" {
        seq += 1;
        assert_eq!(frame["seq"], seq);
        if frame["body"]["kind"] == "completed" {
            completed += 1;
        }
        frame = again.read();
    }
    assert_eq!(frame["type"], "end");
    assert_eq!(completed, 1);
    assert_eq!(again.call(send)["duplicate"], true);
}

#[test]
#[ignore = "Unix socket, temporary SQLite and patch"]
fn real_patch_requires_two_distinct_permissions() -> anyhow::Result<()> {
    use legion::{
        Store,
        cycle::Proposal,
        patch::{self, Receipt, Sources},
    };
    let dir = tempfile::tempdir_in("/tmp")?;
    let repo = dir.path().join("repo");
    fs::create_dir(&repo)?;
    let before = Sources::from([("src/a.rs".into(), "// before\n".into())]);
    let after = Sources::from([("src/a.rs".into(), "// after\n".into())]);
    patch::materialize(&repo, &before)?;
    let receipt = Receipt {
        scope: vec![],
        task: "edit".into(),
        base: patch::base_digest(&repo, &before)?,
        result: Proposal {
            plan: "edit".into(),
            review: "ok".into(),
            evidence: "local".into(),
            attempt: 1,
            diff: patch::diff(&before, &after)?,
        },
    };
    patch::expected(&repo, &receipt)?;
    let detail = serde_json::to_string(&receipt)?;
    let mut store = Store::open(&dir.path().join("legion.sqlite3"), &repo)?;
    let (goal, _) = store.run_cycle("edit", "one", |_| Ok((detail.clone(), vec![])))?;
    let token = patch::token(goal.id, &detail, &store.approval_salt()?)?;
    drop(store);
    let h = launch_at(dir);
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let p = open(&mut c, &repo);
    let status = json!({"op":"goal_status","project":p,"goal":goal.id});
    let action = |op: &str| json!({"op":"cycle","project":p,"operation":{"action":op,"goal":goal.id,"token":token}});
    let pending = c.call(status.clone());
    assert_eq!(pending["waiting"], "approval");
    assert_eq!(
        pending["view"]["actions"],
        json!(["cycle.show", "cycle.approve", "cycle.reject"])
    );
    assert_eq!(pending["view"]["authorized"], json!(["cycle.show"]));
    c.call(request(&p, "approve"));
    assert_eq!(c.call(action("approve"))["type"], "accepted");
    let approved = c.call(status.clone());
    assert_eq!(approved["waiting"], "application");
    assert_eq!(
        approved["view"]["actions"],
        json!(["cycle.show", "cycle.apply", "cycle.reject"])
    );
    assert_eq!(goals::fresh(&h, &p, goal.id)["view"], approved["view"]);
    denied(&mut c, action("apply"));
    c.call(request(&p, "apply"));
    c.call(json!({"op":"revoke_permission"}));
    denied(&mut c, action("apply"));
    assert_eq!(patch::snapshot(&repo)?, before);
    c.call(request(&p, "apply"));
    let response = c.call(action("apply"));
    assert_eq!(response["type"], "accepted", "{response}");
    assert_eq!(patch::snapshot(&repo)?, after);
    assert_eq!(c.call(status)["state"], "applied");
    denied(&mut c, action("apply"));
    Ok(())
}

#[test]
#[ignore = "Unix sockets and temporary patch recovery"]
fn uncertain_patch_requires_fresh_scoped_confirmation_then_unblocks_peer() -> anyhow::Result<()> {
    uncertain_patch(None)
}

#[test]
#[ignore = "Unix sockets and temporary checkout replacements"]
fn uncertain_patch_survives_bind_and_move() -> anyhow::Result<()> {
    uncertain_patch(Some(legion::ProjectDecision::Bind))?;
    uncertain_patch(Some(legion::ProjectDecision::Move))
}

fn uncertain_patch(relink: Option<legion::ProjectDecision>) -> anyhow::Result<()> {
    use legion::{
        Store,
        cycle::Proposal,
        patch::{self, Receipt, Sources},
    };
    let dir = tempfile::tempdir_in("/tmp")?;
    let repo = dir.path().join("repo");
    fs::create_dir(&repo)?;
    let base = Sources::from([
        ("a.py".into(), "a=1\n".into()),
        ("b.py".into(), "b=1\n".into()),
    ]);
    patch::materialize(&repo, &base)?;
    let mut store = Store::open(&dir.path().join("legion.sqlite3"), &repo)?;
    let propose =
        |repo: &Path, s: &mut Store, key: &str, file: &str, text: &str| -> anyhow::Result<_> {
            let old = patch::snapshot(repo)?;
            let mut new = old.clone();
            new.insert(file.into(), text.into());
            let receipt = Receipt {
                scope: vec![],
                task: key.into(),
                base: patch::base_digest(repo, &old)?,
                result: Proposal {
                    plan: key.into(),
                    review: "ok".into(),
                    evidence: "local".into(),
                    attempt: 1,
                    diff: patch::diff(&old, &new)?,
                },
            };
            let detail = serde_json::to_string(&receipt)?;
            let (goal, _) = s.run_cycle(key, key, |_| Ok((detail.clone(), vec![])))?;
            let token = patch::token(goal.id, &detail, &s.approval_salt()?)?;
            s.approve_receipt(goal.id, &token)?;
            Ok((goal.id, token))
        };
    let (a, t) = propose(&repo, &mut store, "first", "a.py", "a=2\n")?;
    let checked = store.pending_patch(a, &t)?.check()?;
    let claim = store.claim_patch(checked)?;
    fs::write(repo.join("a.py"), "local=1\n")?;
    assert!(claim.execute().is_err());
    let repo = if let Some(decision) = relink {
        let project = store.project_id().parse()?;
        let stale = store.patch_intent(a)?.inspect()?.confirmation()?;
        let saved = dir.path().join("saved");
        fs::rename(&repo, &saved)?;
        let dest = if decision == legion::ProjectDecision::Move {
            dir.path().join("new")
        } else {
            repo
        };
        fs::create_dir(&dest)?;
        for name in ["a.py", "b.py"] {
            fs::copy(saved.join(name), dest.join(name))?;
        }
        store.resolve_project(project, &dest, decision)?;
        let inspection = store.patch_intent(a)?.inspect()?;
        assert_ne!(inspection.confirmation()?, stale);
        assert!(store.confirm_recovery(inspection, &stale).is_err());
        assert!(store.approve_receipt(a, &t).is_err());
        dest
    } else {
        repo
    };
    let (b, key) = propose(&repo, &mut store, "second", "b.py", "b=2\n")?;
    drop(store);
    let h = launch_at(dir);
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let p = open(&mut c, &repo);
    let preview = || json!({"op":"cycle","project":p,"operation":{"action":"reconcile","goal":a}});
    let resolve = |code: &Value| json!({"op":"cycle","project":p,"operation":{"action":"reconcile","goal":a,"confirm":code}});
    let apply =
        || json!({"op":"cycle","project":p,"operation":{"action":"apply","goal":b,"token":key}});
    let status = || json!({"op":"goal_status","project":p,"goal":a});
    let uncertain = c.call(status());
    assert_eq!(uncertain["waiting"], "uncertain");
    assert_eq!(uncertain["view"]["phase"], "reconcile");
    assert_eq!(
        uncertain["view"]["authorized"],
        json!(["cycle.show", "cycle.reconcile"])
    );
    c.call(request(&p, "apply"));
    assert_eq!(c.call(apply())["code"], "operation_uncertain");
    let info = c.call(preview());
    assert_eq!(info["outcome"], "rejected", "{info}");
    let confirm = resolve(&info["confirmation"]);
    denied(&mut c, confirm.clone());
    c.call(request(&p, "approve"));
    denied(&mut c, confirm.clone());
    c.call(json!({"op":"revoke_permission"}));
    fs::write(repo.join("a.py"), "local=2\n")?;
    c.call(request(&p, "apply"));
    assert_eq!(c.call(confirm.clone())["code"], "patch_conflict");
    fs::write(repo.join("a.py"), "local=1\n")?;
    let fresh = resolve(&c.call(preview())["confirmation"]);
    denied(&mut c, fresh.clone());
    c.call(request(&p, "apply"));
    assert_eq!(c.call(fresh.clone())["type"], "accepted");
    assert_eq!(c.call(status())["state"], "rejected");
    c.call(request(&p, "apply"));
    assert_eq!(c.call(fresh)["code"], "not_active");
    c.call(request(&p, "apply"));
    assert_eq!(c.call(apply())["type"], "accepted");
    c.call(request(&p, "apply"));
    assert_eq!(c.call(apply())["code"], "not_active");
    assert_eq!(fs::read_to_string(repo.join("a.py"))?, "local=1\n");
    assert_eq!(fs::read_to_string(repo.join("b.py"))?, "b=2\n");
    Ok(())
}

#[test]
#[ignore = "Unix sockets and temporary projects"]
fn desktop_renews_file_permissions_without_preassigned_roots() {
    let h = launch_desktop();
    let mut client = h.raw();
    client.call(hello(Some(h.ticket)));
    let roots = ["a", "b"].map(|name| {
        let path = h.dir.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("README"), name).unwrap();
        open(&mut client, &path)
    });
    let [a, b] = &roots;
    denied(&mut client, files::read(a, "README"));
    let grant = client.call(request(a, "files"));
    assert_eq!(grant["active"]["project"], *a);
    denied(&mut client, files::read(b, "README"));
    let doc = client.call(files::read(a, "README"));
    assert_eq!(doc["text"], "a");
    let save = files::save(a, &doc["revision"]);
    denied(&mut client, save.clone());
    client.call(request(a, "file_write"));
    denied(&mut client, files::read(a, "README"));
    denied(&mut client, files::save(b, &doc["revision"]));
    assert_ne!(client.call(save.clone())["type"], "error");
    denied(&mut client, save);
    client.call(request(b, "files"));
    assert_eq!(client.call(files::read(b, "README"))["text"], "b");
    client.call(json!({"op":"revoke_permission"}));
    denied(&mut client, files::read(b, "README"));
    assert_eq!(
        fs::read_to_string(h.dir.path().join("a/README")).unwrap(),
        "edited"
    );
}
