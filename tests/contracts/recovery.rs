use super::*;
use serde_json::{Value, json};
use uuid::Uuid;

fn drain(c: &mut Client, first: Value) -> Vec<Value> {
    let mut out = vec![first];
    while out.last().unwrap()["type"] != "end" {
        out.push(c.read());
    }
    out
}

fn watch(c: &mut Client, project: Uuid, task: Uuid, after: u64) -> Vec<Value> {
    let first = c.call(json!({"op":"watch","project":project,"task":task,"after":after}));
    drain(c, first)
}

fn start(c: &mut Client, project: Uuid, thread: Uuid, task: Uuid) -> Value {
    c.call(json!({"op":"start","project":project,"thread":thread,"task":task}))
}

fn states(events: &[Value]) -> Vec<&str> {
    events
        .iter()
        .filter(|e| e["type"] == "event")
        .map(|e| e["state"].as_str().unwrap())
        .collect()
}

#[test]
#[ignore = "Requiere procesos y sockets Unix reales fuera del verificador aislado. Usar --include-ignored."]
fn restart_interrupts_without_repeating_running() {
    let mut h = host();
    let p = Uuid::new_v4();
    let t = Uuid::new_v4();
    let th = Uuid::new_v4();
    let mut c = h.connect();
    let first = start(&mut c, p, th, t);
    assert_eq!(first["type"], "accepted");
    assert!(!first["duplicate"].as_bool().unwrap());
    let running = c.call(json!({"op":"watch","project":p,"task":t,"after":0}));
    assert_eq!(running["state"], "running");
    let cursor = running["seq"].as_u64().unwrap();
    drop(c);

    h.restart();
    let mut c = h.connect();
    let duplicate = start(&mut c, p, th, t);
    assert_eq!(duplicate["type"], "accepted");
    assert!(duplicate["duplicate"].as_bool().unwrap());
    let events = watch(&mut c, p, t, cursor);
    assert_eq!(events.last().unwrap()["type"], "end");
    let states = states(&events);
    assert_eq!(states.last().copied(), Some("interrupted"));
    assert!(!states.contains(&"running"));
}

#[test]
#[ignore = "Requiere procesos y sockets Unix reales fuera del verificador aislado. Usar --include-ignored."]
fn conflict_cancel_and_cross_project_completion() {
    let h = host();
    let mut a = h.connect();
    let mut b = h.connect();
    let task = Uuid::new_v4();
    let pa = Uuid::new_v4();
    let pb = Uuid::new_v4();
    let sa = start(&mut a, pa, Uuid::new_v4(), task);
    let sb = start(&mut b, pb, Uuid::new_v4(), task);
    assert_eq!(sa["type"], "accepted");
    assert!(!sa["duplicate"].as_bool().unwrap());
    assert_eq!(sb["type"], "accepted");
    assert!(!sb["duplicate"].as_bool().unwrap());
    let conflict = start(&mut a, pa, Uuid::new_v4(), task);
    assert_eq!(conflict["type"], "error");
    assert_eq!(conflict["code"], "task_conflict");
    let cancel = a.call(json!({"op":"cancel","project":pa,"task":task}));
    assert_eq!(cancel["type"], "accepted");
    let ea = watch(&mut a, pa, task, 0);
    let eb = watch(&mut b, pb, task, 0);
    assert_eq!(states(&ea).last().copied(), Some("cancelled"));
    assert_eq!(states(&eb).last().copied(), Some("completed"));
}

#[test]
#[ignore = "Unix sockets and temporary diagnostics database"]
fn future_cursor_is_scoped_to_the_task_and_keeps_session_usable() {
    let h = host();
    let mut c = h.connect();
    let p = Uuid::new_v4();
    let t = Uuid::new_v4();
    assert_eq!(start(&mut c, p, Uuid::new_v4(), t)["type"], "accepted");
    let events = watch(&mut c, p, t, 0);
    let end = events[events.len() - 2]["seq"].as_u64().unwrap();
    let other = Uuid::new_v4();
    assert_eq!(start(&mut c, p, Uuid::new_v4(), other)["type"], "accepted");
    let query = |task, after| json!({"op":"watch","project":p,"task":task,"after":after});
    for cursor in [end + 1, u64::MAX] {
        assert_eq!(c.call(query(t, cursor))["code"], "invalid_cursor");
    }
    assert_eq!(
        c.call(query(Uuid::new_v4(), end + 1))["code"],
        "unknown_task"
    );
    assert_eq!(c.call(query(t, end))["type"], "end");
}
