//! Seed a closed profile, then observe only through the public Unix protocol.
use super::*;
use legion::{
    Store,
    cycle::{Admission, Checkpoint, GoalBoundary},
    subtasks::Stage,
};
use legion_client::unix::Live;
use legion_protocol::{
    Reply,
    capabilities::{Capabilities, EngineCapability},
};

fn client(h: &Host) -> Client {
    let mut c = h.raw();
    let hello = c.call(hello(None));
    let caps = hello["capabilities"].as_array().unwrap();
    assert!(caps.contains(&json!("goal.view")) && caps.contains(&json!("goal.text")));
    c
}
fn query(p: &Value, id: i64) -> Value {
    json!({"op":"goal_status","project":p,"goal":id})
}
pub(super) fn fresh(h: &Host, p: &Value, id: i64) -> Value {
    let mut c = client(h);
    let status = c.call(query(p, id));
    assert_eq!(status["project"], *p, "{status}");
    assert_eq!(status["goal"], id);
    assert_eq!(status["type"], "goal_status");
    let last = status["last_seq"].as_i64().unwrap();
    let event = c.call(json!({"op":"goal_event","project":p,"goal":id,"after":last-1}));
    assert_eq!(event["seq"], last);
    assert_eq!(event["state"], status["state"]);
    status
}

#[test]
#[ignore = "Unix sockets and temporary profile"]
fn manual_goals_keep_their_origin_across_connections_and_restarts() {
    let mut h = launch_desktop();
    let mut c = client(&h);
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let p = open(&mut c, a.path());
    let q = open(&mut c, b.path());
    let thread = c.call(streaming::chat(
        &p,
        json!({"action":"create","title":"origin"}),
    ))["thread"]
        .clone();
    assert!(thread.is_string());
    let key = Uuid::new_v4();
    let add = |project, thread| json!({"op":"goal_add","project":project,"thread":thread,"objective":"demo","key":key});
    assert_eq!(c.call(add(&q, &thread))["code"], "unknown_thread");
    let id = c.call(add(&p, &thread))["goal"].as_i64().unwrap();
    assert_eq!(c.call(add(&p, &thread))["duplicate"], true);
    assert_eq!(c.call(add(&p, &Value::Null))["code"], "task_conflict");
    let first = fresh(&h, &p, id);
    let v = &first["view"];
    assert_eq!(v["thread"], thread);
    assert_eq!(v["kind"], "manual");
    assert_eq!(v["authorized"], json!(["goal.pause", "goal.cancel"]));
    assert_eq!(c.call(query(&q, id))["code"], "unknown_task");
    drop(c);
    h.restart();
    let mut c = client(&h);
    // Enumeration is by UUID, independent of registration order.
    let mut after = Value::Null;
    let mut recovered = vec![];
    loop {
        let row = c.call(json!({"op":"project_next","after":after}));
        if row["type"] == "end" {
            break;
        }
        assert!(row["project"].is_string() && row["project"] != after);
        after = row["project"].clone();
        let found = c.call(json!({"op":"goal_next","project":after,"after":0}));
        if found["type"] == "goal" {
            recovered.push(fresh(&h, &after, found["goal"].as_i64().unwrap()));
        } else {
            assert_eq!(found["type"], "end");
        }
    }
    assert_eq!(recovered, std::slice::from_ref(&first));
    for (action, phase, allowed) in [
        (
            "pause",
            "manual_pause",
            json!(["goal.resume", "goal.cancel"]),
        ),
        ("resume", "queued", json!(["goal.pause", "goal.cancel"])),
        ("cancel", "cancelled", json!([])),
    ] {
        c.call(json!({"op":"goal_change","project":p,"goal":id,"action":action}));
        let s = fresh(&h, &p, id);
        assert_eq!(s["view"]["phase"], phase);
        assert_eq!(s["view"]["uuid"], v["uuid"]);
        assert_eq!(s["view"]["actions"], allowed);
        assert_eq!(s["view"]["authorized"], allowed);
    }
}

fn label(task: &str) -> String {
    json!([{"task":task,"context":["hidden-context"],"key":"private-key","autonomous":true,"quota":"balanced"},
           {"mode":"team"},{"policy":"private-policy"}]).to_string()
}

#[test]
#[ignore = "Unix sockets and temporary catalog"]
fn utf8_objective_survives_without_private_label_or_split_code_points() -> anyhow::Result<()> {
    let dir = tempfile::tempdir_in("/tmp")?;
    let repo = tempfile::tempdir()?;
    let db = dir.path().join("legion.sqlite3");
    let mut store = Store::open(&db, repo.path())?;
    let task = format!(
        "{}🐐{}{}",
        "a".repeat(2047),
        "\u{1}".repeat(2048),
        "ñ".repeat(1950)
    );
    assert!(task.len() <= 8000);
    let id = store.claim_host_cycle(&label(&task), "one")?.0.id;
    store.finish_host_cycle(id, Err(anyhow::anyhow!("simulated")))?;
    drop(store);
    let h = launch_at(dir);
    let mut c = client(&h);
    let p = open(&mut c, repo.path());
    let first = c.call(json!({"op":"goal_next","project":p,"after":0}));
    assert_eq!(first["truncated"], true);
    let status = fresh(&h, &p, id);
    let view = &status["view"];
    assert_eq!(first["objective"], view["objective"]);
    assert_eq!(view["next"], 2047);
    for private in [
        "host-v1:",
        "private-key",
        "hidden-context",
        "private-policy",
    ] {
        assert!(!status.to_string().contains(private));
        assert!(!first.to_string().contains(private));
    }
    let text = |uuid: &Value, offset: usize| json!({"op":"goal_text","project":p,"goal":id,"uuid":uuid,"offset":offset});
    for offset in [2048, task.len(), task.len() + 1] {
        assert_eq!(
            c.call(text(&view["uuid"], offset))["code"],
            "invalid_cursor"
        );
    }
    assert_eq!(
        c.call(text(&json!(Uuid::new_v4()), 0))["code"],
        "unknown_task"
    );
    assert!(
        c.call(text(&view["uuid"], 2047))["chunk"]
            .as_str()
            .unwrap()
            .starts_with('🐐')
    );
    let mut caps = Capabilities::default();
    caps.engine.insert(EngineCapability::Workspace);
    let mut live = Live::open(&db, Some(h.dir.path()), repo.path(), caps)?;
    let Reply::GoalStatus {
        view: Some(full), ..
    } = live.goal_status(id)?
    else {
        panic!()
    };
    assert_eq!(full.objective, task);
    assert_eq!(full.next, None);
    Ok(())
}

#[test]
#[ignore = "Unix sockets, real durable checkpoints without providers"]
fn every_pause_has_a_distinct_route_and_only_scheduled_work_has_a_date() -> anyhow::Result<()> {
    let dir = tempfile::tempdir_in("/tmp")?;
    let root = tempfile::tempdir()?;
    let mut store = Store::open(&dir.path().join("legion.sqlite3"), root.path())?;
    let mut start =
        |key| -> anyhow::Result<_> { Ok(store.claim_host_cycle(&label(key), key)?.0.id) };
    let [plan, dispatch, stalled, review, quota, held] =
        ["plan", "dispatch", "stalled", "review", "quota", "held"].map(|k| start(k).unwrap());
    let stage: Stage = serde_json::from_value(
        json!({"base":"check","completed":[0],"edits":[],"plan":{"reason":"demo","tasks":[
        {"task":"one","slot":0,"files":["a"],"after":[]},{"task":"two","slot":1,"files":["b"],"after":[]}]}}),
    )?;
    store.stage_goal(plan, &stage, false)?;
    store.goal_boundary(dispatch, &GoalBoundary::Plan, false)?;
    store.stage_goal(stalled, &stage, false)?;
    store.goal_boundary(stalled, &GoalBoundary::Stalled, false)?;
    let point: Checkpoint = serde_json::from_value(
        json!({"worker":"test","edges":[],"receipt":{"base":"check","task":"test","result":{"plan":"demo","diff":"diff","evidence":"ok","review":"ready","attempt":1}}}),
    )?;
    store.verified_cycle(review, &point, true)?;
    let sending = store
        .claim_host_cycle(&label("reviewing"), "reviewing")?
        .0
        .id;
    store.verified_cycle(sending, &point, false)?;
    let a = Admission {
        memory_digest: None,
        base: "check".into(),
        adapter: "codex".into(),
        model: "test".into(),
        stage: Some(stage),
    };
    let disabled = store.claim_host_cycle(&label("disabled"), "disabled")?.0.id;
    for id in [quota, held, disabled] {
        store.quota_wait(id, Uuid::new_v4(), &a, Some(4102444800), "test", false)?;
    }
    assert!(store.quota_control(held, true)?);
    drop(store);
    let mut h = launch_scheduled(dir, Some(root.path()));
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let p = open(&mut c, root.path());
    for (id, phase, actions) in [
        (
            plan,
            "resume_plan",
            json!(["cycle.continue", "cycle.cancel"]),
        ),
        (dispatch, "dispatch_uncertain", json!(["cycle.cancel"])),
        (sending, "dispatch_uncertain", json!([])),
        (stalled, "stalled", json!(["cycle.cancel"])),
        (
            review,
            "awaiting_coordinator",
            json!(["cycle.switch", "cycle.cancel"]),
        ),
        (quota, "quota", json!(["cycle.pause", "cycle.cancel"])),
        (
            held,
            "quota_hold",
            json!(["cycle.continue", "cycle.cancel"]),
        ),
    ] {
        let s = fresh(&h, &p, id);
        let v = &s["view"];
        assert_eq!(v["phase"], phase, "{s}");
        assert_eq!(v["actions"], actions);
        assert_eq!(v["authorized"], json!([]));
        assert_eq!(v["scheduled"], id == quota);
        if id == quota {
            assert_eq!(s["retry_at"], 4102444800u64);
        } else {
            assert!(s["retry_at"].is_null());
        }
        if [plan, quota, held].contains(&id) {
            assert_eq!(v["progress"]["completed"], 1, "{s}");
            assert_eq!(v["progress"]["total"], 2);
        }
    }
    let cancel = json!({"op":"cycle","project":p,"operation":{"goal":quota,"action":"cancel"}});
    denied(&mut c, cancel.clone());
    c.call(request(&p, "cancel"));
    assert_eq!(
        c.call(query(&p, quota))["view"]["authorized"],
        json!(["cycle.cancel"])
    );
    assert_eq!(c.call(cancel)["type"], "accepted");
    let s = fresh(&h, &p, quota);
    assert_eq!(s["state"], "cancelled");
    assert_eq!(s["view"]["actions"], json!([]));
    assert_eq!(s["view"]["scheduled"], false);
    assert!(s["waiting"].is_null() && s["retry_at"].is_null());
    drop(c);
    // A restart without --quota-root must not display a stale scheduled wakeup.
    h.restart();
    assert_eq!(fresh(&h, &p, quota), s);
    let no_timer = fresh(&h, &p, disabled);
    assert_eq!(no_timer["view"]["phase"], "quota");
    assert_eq!(no_timer["view"]["scheduled"], false);
    assert!(no_timer["retry_at"].is_null());
    assert_eq!(
        fresh(&h, &p, held)["view"]["actions"],
        json!(["cycle.cancel"])
    );
    Ok(())
}

#[test]
#[ignore = "Unix sockets and an isolated pre-seeded catalog"]
fn damaged_receipt_is_unavailable_without_blocking_a_second_project() -> anyhow::Result<()> {
    let dir = tempfile::tempdir_in("/tmp")?;
    let db = dir.path().join("legion.sqlite3");
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let mut store = Store::open(&db, a.path())?;
    let id = store.claim_host_cycle(&label("damaged"), "damaged")?.0.id;
    store.finish_host_cycle(id, Ok(("{".into(), vec![])))?;
    let token = legion::patch::token(id, "{", &store.approval_salt()?)?;
    drop(store);
    // Closed profile only. The token matches, but the JSON is incomplete.
    rusqlite::Connection::open(&db)?.execute(
        "INSERT INTO cycle_intents(goal,token,expected) VALUES(?,?,?)",
        rusqlite::params![id, token, "a".repeat(64)],
    )?;
    let mut h = launch_at(dir);
    let mut cursor = None;
    for round in 0..2 {
        let mut c = client(&h);
        let q = open(&mut c, b.path());
        let reply =
            c.call(json!({"op":"goal_add","project":q,"key":Uuid::new_v4(),"objective":"healthy"}));
        assert_eq!(reply["state"], "queued", "{reply}");
        let p = open(&mut c, a.path());
        let status = fresh(&h, &p, id);
        assert_eq!(status["waiting"], "uncertain");
        assert_eq!(status["view"]["phase"], "unavailable");
        assert_eq!(status["view"]["actions"], json!([]));
        assert_eq!(status["view"]["authorized"], json!([]));
        let seq = status["last_seq"].as_i64().unwrap();
        assert_eq!(*cursor.get_or_insert(seq), seq);
        assert_eq!(c.call(query(&q, id))["code"], "unknown_task");
        drop(c);
        if round == 0 {
            h.restart();
        }
    }
    Ok(())
}

#[test]
#[ignore = "Real idle timeout, temporary profile and cold CLI backup"]
fn scheduler_releases_cold_backup_after_last_automatic_wait() -> anyhow::Result<()> {
    use std::{thread, time::Duration};
    let dir = tempfile::tempdir_in("/tmp")?;
    let root = tempfile::tempdir()?;
    let mut store = Store::open(&dir.path().join("legion.sqlite3"), root.path())?;
    let id = store.claim_host_cycle(&label("timer"), "timer")?.0.id;
    let a = Admission {
        memory_digest: None,
        adapter: "codex".into(),
        model: "test".into(),
        base: "check".into(),
        stage: None,
    };
    store.quota_wait(id, Uuid::new_v4(), &a, Some(4102444800), "wait", false)?;
    drop(store);
    let mut h = launch_scheduled(dir, Some(root.path()));
    thread::sleep(Duration::from_millis(2600));
    assert!(h.child.try_wait()?.is_none());
    let busy = cli::cli(&h).args(["backup", "preview", "--all"]).output()?;
    assert!(
        !busy.status.success() && String::from_utf8_lossy(&busy.stderr).contains("profile_busy"),
        "{busy:?}"
    );
    let mut c = h.raw();
    c.call(hello(Some(h.ticket)));
    let p = open(&mut c, root.path());
    c.call(request(&p, "cancel"));
    let cancel =
        c.call(json!({"op":"cycle","project":p,"operation":{"goal":id,"action":"cancel"}}));
    assert_eq!(cancel["type"], "accepted", "{cancel}");
    assert_eq!(c.call(query(&p, id))["state"], "cancelled");
    drop(c);
    for _ in 0..120 {
        if h.child.try_wait()?.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let exit = h.child.try_wait()?;
    assert!(exit.is_some_and(|s| s.success()), "host exit: {exit:?}");
    let dest = tempfile::tempdir()?;
    let key = h.dir.path().join("test-key");
    assert!(
        cli::cli(&h)
            .args(["backup", "keygen"])
            .arg(&key)
            .output()?
            .status
            .success()
    );
    let saved = cli::cli(&h)
        .args(["backup", "create"])
        .arg(dest.path())
        .args(["--all", "--key-file"])
        .arg(key)
        .output()?;
    assert!(saved.status.success(), "{saved:?}");
    assert_eq!(fs::read_dir(dest.path())?.count(), 1);
    Ok(())
}
