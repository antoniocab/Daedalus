//! D-018.3: real Unix sockets, local Cabra only. Every host owns a temporary database.
use super::cli::cli;
use super::*;

fn client(h: &Host) -> Client {
    let mut c = h.raw();
    let hello = c.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat"]}}));
    assert!(
        hello["capabilities"]
            .as_array()
            .unwrap()
            .contains(&json!("chat.watch"))
    );
    c
}
pub(super) fn chat(p: &Value, op: Value) -> Value {
    json!({"op":"chat","project":p,"operation":op})
}
pub(super) fn watch(p: &Value, t: &Value, after: u64) -> Value {
    json!({"op":"chat_watch","project":p,"thread":t,"after":after})
}
fn start(h: &Host, text: &str) -> (Client, Value, Value, Value) {
    let mut c = client(h);
    let p = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let t = c.call(chat(&p, json!({"action":"create","title":"Cabra"})))["thread"].clone();
    let send = chat(
        &p,
        json!({"action":"send_local","thread":t,"key":Uuid::new_v4(),"text":text}),
    );
    assert_eq!(c.call(send.clone())["duplicate"], false);
    (c, p, t, send)
}
fn follow(h: &Host, t: &Value, after: u64) -> Child {
    cli(h)
        .args([
            "thread",
            "watch",
            t.as_str().unwrap(),
            "--after",
            &after.to_string(),
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
#[ignore = "Sockets Unix, ambos binarios y Cabra local"]
fn cli_disconnect_mid_delta_then_reconnect_while_second_project_runs() {
    let h = paced_host(150);
    let text = "🐐á中!".repeat(384);
    let (mut control, p, t, send) = start(&h, &text);
    let mut first = follow(&h, &t, 0);
    let mut lines = BufReader::new(first.stdout.take().unwrap()).lines();
    let mut events = vec![];
    for _ in 0..3 {
        events.push(serde_json::from_str::<Value>(&lines.next().unwrap().unwrap()).unwrap());
    }
    assert_eq!(events[2]["body"]["text"], "🐐á中!".repeat(32));
    first.kill().unwrap();
    first.wait().unwrap();
    drop(lines);
    let mut second = follow(&h, &t, 3);
    let mut tail = BufReader::new(second.stdout.take().unwrap()).lines();
    let next: Value = serde_json::from_str(&tail.next().unwrap().unwrap()).unwrap();
    assert_eq!(next["seq"], 4);
    events.push(next);
    let other = tempfile::tempdir().unwrap();
    let q = control.call(json!({"op":"project_open","root":other.path()}))["project"].clone();
    assert_ne!(p, q);
    assert_eq!(control.call(watch(&q, &t, 0))["code"], "unknown_thread");
    assert_eq!(
        control.call(chat(&q, json!({"action":"create","title":"B"})))["project"],
        q
    );
    assert!(
        control.call(chat(&p, json!({"action":"info","thread":t})))["last_seq"]
            .as_u64()
            .unwrap()
            < 15
    );
    assert_eq!(control.call(send)["duplicate"], true);
    for line in tail {
        events.push(serde_json::from_str(&line.unwrap()).unwrap());
    }
    assert!(second.wait().unwrap().success());
    assert_eq!(events.len(), 15);
    for (i, e) in events.iter().enumerate() {
        assert_eq!(e["project"], p);
        assert_eq!(e["thread"], t);
        assert_eq!(e["seq"], i + 1);
    }
    assert_eq!(events[14]["body"]["kind"], "completed");
    assert_eq!(
        events[2..14]
            .iter()
            .map(|e| e["body"]["text"].as_str().unwrap())
            .collect::<String>(),
        text
    );
    assert_eq!(control.call(watch(&p, &t, 15))["type"], "end");
}

#[test]
#[ignore = "Sockets Unix y Cabra local"]
fn cancelling_wakes_readers_and_rejects_bad_cursors() {
    let h = paced_host(250);
    let (mut c, p, t, send) = start(&h, &"hola".repeat(300));
    let mut a = client(&h);
    let mut b = client(&h);
    for reader in [&mut a, &mut b] {
        assert_eq!(reader.call(watch(&p, &t, 1))["seq"], 2);
    }
    let cancel = chat(
        &p,
        json!({"action":"cancel","thread":t,"key":send["operation"]["key"]}),
    );
    assert_eq!(c.call(cancel)["type"], "saved");
    for reader in [&mut a, &mut b] {
        let mut frame = reader.read();
        while frame["body"]["kind"] == "delta" {
            frame = reader.read();
        }
        assert_eq!(frame["body"]["kind"], "cancelled");
        assert_eq!(reader.read()["type"], "end");
    }
    for n in [500, u64::MAX] {
        assert_eq!(c.call(watch(&p, &t, n))["code"], "invalid_cursor");
    }
    let mut denied = h.raw();
    denied.call(json!({"op":"negotiate","requested":{"engine":["workspace","memory"]}}));
    assert_eq!(denied.call(watch(&p, &t, 0))["code"], "permission_denied");
}

#[test]
#[ignore = "Sockets Unix y Cabra local"]
fn kill_host_mid_stream_recovers_once_without_resending() {
    let mut h = paced_host(250);
    let (mut c, p, t, send) = start(&h, &"x".repeat(2048));
    assert_eq!(c.call(watch(&p, &t, 2))["seq"], 3);
    h.restart();
    let mut reader = client(&h);
    let mut frame = reader.call(watch(&p, &t, 3));
    let mut cursor = 3;
    while frame["body"]["kind"] == "delta" {
        cursor += 1;
        frame = reader.read();
    }
    assert_eq!(frame["seq"], cursor + 1);
    assert_eq!(frame["body"]["kind"], "interrupted");
    assert_eq!(reader.read()["type"], "end");
    assert_eq!(reader.call(send)["duplicate"], true);
    h.restart();
    assert_eq!(client(&h).call(watch(&p, &t, cursor + 1))["type"], "end");
}

#[test]
#[ignore = "Two Unix clients with a temporary host"]
fn draft_revision_survives_restart_and_rejects_late_writes_after_send() {
    let mut h = host();
    let mut a = client(&h);
    let mut b = client(&h);
    let p = a.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let t = a.call(chat(&p, json!({"action":"create","title":"draft"})))["thread"].clone();
    let info = || chat(&p, json!({"action":"info","thread":t}));
    let save = |rev: &Value, text: &str| {
        chat(
            &p,
            json!({"action":"draft","thread":t,"revision":rev,"text":text,"attachments":["README"]}),
        )
    };
    let old = b.call(info())["draft_revision"].clone();
    assert_eq!(old, json!(Uuid::nil()));
    let first = a.call(save(&old, "one"))["revision"].clone();
    assert!(first.is_string());
    assert_eq!(b.call(save(&old, "late"))["code"], "draft_conflict");
    let second = a.call(save(&first, "two"))["revision"].clone();
    let last = a.call(save(&second, "one"))["revision"].clone();
    assert_ne!(first, last);
    h.restart();
    let mut c = client(&h);
    assert_eq!(c.call(info())["draft_revision"], last);
    let stale = c.call(chat(&p,json!({"action":"send_local","thread":t,"text":"one","key":Uuid::new_v4(),"draft_revision":first})));
    assert_eq!(stale["code"], "draft_conflict");
    assert_eq!(c.call(info())["draft_revision"], last);
    assert_eq!(c.call(save(&first, "late"))["code"], "draft_conflict");
    let ack = c.call(chat(
        &p,
        json!({"action":"send_local","thread":t,"key":Uuid::new_v4()}),
    ));
    assert_eq!(ack["duplicate"], false, "{ack}");
    assert_eq!(c.call(save(&last, "one"))["code"], "draft_conflict");
    let cleared = c.call(info());
    assert_ne!(cleared["draft_revision"], last);
    assert_eq!(cleared["text"], "");
    assert_eq!(cleared["attachments"], json!([]));
}

#[test]
#[ignore = "Two Unix clients, temporary catalog with 30,000 events"]
fn fork_latency_across_projects() -> anyhow::Result<()> {
    use std::time::Instant;
    let dir = tempfile::tempdir_in("/tmp")?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;
    let root_a = dir.path().join("a");
    let root_b = dir.path().join("b");
    std::fs::create_dir(&root_a)?;
    std::fs::create_dir(&root_b)?;
    let path = dir.path().join("legion.sqlite3");
    let mut store = legion::Store::open(&path, &root_a)?;
    let source = store.new_thread("source".into(), None)?;
    let project = store.project_id().to_owned();
    drop(store);
    // Seed only before the host takes ownership. One long, completed turn.
    let db = rusqlite::Connection::open(&path)?;
    let user = json!({"kind":"user","request":Uuid::new_v4(),"provider":"cabra","message":{"text":"seed","attachments":[]},"history":false,"shared_files":false,"revision":null});
    db.execute(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<30000)
        INSERT INTO chat_events(project,session,seq,body)
        SELECT ?1,?2,i,CASE i WHEN 1 THEN ?3 WHEN 30000 THEN ?4 ELSE ?5 END FROM n",
        rusqlite::params![
            project,
            source.to_string(),
            user.to_string(),
            r#"{"kind":"completed"}"#,
            r#"{"kind":"delta","text":"chunk"}"#
        ],
    )?;
    drop(db);
    let (child, ticket) = launch(dir.path());
    let h = Host { dir, child, ticket };
    let mut a = client(&h);
    let mut b = client(&h);
    let pa = a.call(json!({"op":"project_open","root":root_a}))["project"].clone();
    assert_eq!(pa, project);
    let pb = b.call(json!({"op":"project_open","root":root_b}))["project"].clone();
    let t = b.call(chat(&pb, json!({"action":"create","title":"B"})))["thread"].clone();
    let info = chat(&pb, json!({"action":"info","thread":t}));
    assert_eq!(b.call(info.clone())["last_seq"], 0);
    let mut times = vec![];
    for _ in 0..3 {
        let req = Request::new(serde_json::from_value(chat(
            &pa,
            json!({"action":"create","from":source,"title":"copy"}),
        ))?);
        a.request = req.request;
        let start = Instant::now();
        send(a.stream.get_mut(), &req)?;
        std::thread::sleep(Duration::from_millis(2));
        let probe = Instant::now();
        assert_eq!(b.call(info.clone())["thread"], t);
        let latency = probe.elapsed();
        let reply = a.read();
        let elapsed = start.elapsed();
        let fork = &reply["thread"];
        assert!(fork.is_string() && *fork != json!(source), "{reply}");
        assert_eq!(
            a.call(chat(&pa, json!({"action":"info","thread":fork})))["last_seq"],
            30000
        );
        assert_eq!(
            a.call(chat(
                &pa,
                json!({"action":"event","thread":fork,"after":29999})
            ))["body"]["kind"],
            "completed"
        );
        assert_eq!(
            b.call(chat(&pb, json!({"action":"info","thread":fork})))["code"],
            "unknown_thread"
        );
        eprintln!("30k fork and probe {elapsed:?}, project B {latency:?}");
        times.push(latency);
    }
    times.sort();
    eprintln!("project B median {:?}, max {:?}", times[1], times[2]);
    Ok(())
}
