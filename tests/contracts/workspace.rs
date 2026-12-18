use super::*;

fn connect(h: &Host) -> Client {
    let mut c = h.raw();
    let ready = c.call(json!({"op":"negotiate","requested":{"engine":["workspace"]}}));
    assert_eq!(ready["granted"]["engine"], json!(["workspace"]));
    c
}

#[test]
#[ignore = "Requiere sockets Unix y procesos locales"]
fn workspace_is_explicit_and_lazy() {
    let h = host();
    let open = json!({"op":"project_open","root":h.dir.path()});
    assert_eq!(h.raw().call(open.clone())["code"], "hello_required");
    assert_eq!(h.connect().call(open.clone())["code"], "permission_denied");
    let mut c = connect(&h);
    assert!(!h.dir.path().join("legion.sqlite3").exists());
    assert_eq!(
        c.call(json!({"op":"project_open","root":"."}))["code"],
        "invalid_request"
    );
    let project = c.call(open)["project"].clone();
    assert!(project.is_string());
    assert_eq!(
        c.call(json!({"op":"goal_next","project":project,"after":-1}))["code"],
        "invalid_cursor"
    );
    assert_eq!(
        c.call(json!({"op":"goal_next","project":Uuid::new_v4(),"after":0}))["code"],
        "unknown_project"
    );
    assert!(!h.dir.path().join("diagnostics.sqlite3").exists());
}

#[test]
#[ignore = "Requiere sockets Unix y procesos locales"]
fn clients_share_a_durable_queue_and_resume_by_seq() {
    let mut h = host();
    let mut a = connect(&h);
    let mut b = connect(&h);
    let open = json!({"op":"project_open","root":h.dir.path()});
    let p = a.call(open.clone())["project"].clone();
    assert!(p.is_string());
    assert_eq!(b.call(open.clone())["project"], p);
    let key = Uuid::new_v4();
    let add = json!({"op":"goal_add","project":p,"key":key,"objective":"demo"});
    let (one, two) = std::thread::scope(|s| {
        let first = s.spawn(|| a.call(add.clone()));
        let second = b.call(add.clone());
        (first.join().unwrap(), second)
    });
    let id = one["goal"].as_i64().unwrap();
    assert_eq!(two["goal"], id);
    assert_ne!(one["duplicate"], two["duplicate"]);
    let mut conflict = add.clone();
    conflict["objective"] = json!("other");
    assert_eq!(a.call(conflict)["code"], "task_conflict");
    let change = |action: &str| json!({"op":"goal_change","project":p,"goal":id,"action":action});
    let event = |after: i64| json!({"op":"goal_event","project":p,"goal":id,"after":after});
    let first = b.call(event(0));
    assert_eq!(first["state"], "queued");
    assert_eq!(a.call(change("pause"))["state"], "paused");
    assert_eq!(b.call(change("pause"))["code"], "invalid_transition");
    h.restart();
    let mut c = connect(&h);
    assert_eq!(c.call(open)["project"], p);
    assert_eq!(c.call(add)["duplicate"], true);
    assert_eq!(c.call(change("resume"))["state"], "queued");
    assert_eq!(c.call(change("cancel"))["state"], "cancelled");
    let mut seq = first["seq"].as_i64().unwrap();
    for state in ["paused", "queued", "cancelled"] {
        let row = c.call(event(seq));
        assert_eq!(row["state"], state);
        assert!(row["seq"].as_i64().unwrap() > seq);
        seq = row["seq"].as_i64().unwrap();
    }
    assert_eq!(c.call(event(seq))["type"], "end");
}

#[test]
#[ignore = "Requiere sockets Unix y procesos locales"]
fn project_and_goal_cursors_never_cross_projects() {
    let h = host();
    let mut c = connect(&h);
    let other = tempfile::tempdir().unwrap();
    let p = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let q = c.call(json!({"op":"project_open","root":other.path()}))["project"].clone();
    assert_ne!(p, q);
    let first = c.call(json!({"op":"project_next","after":null}));
    let second = c.call(json!({"op":"project_next","after":first["project"]}));
    assert!(
        first["project"] == p && second["project"] == q
            || first["project"] == q && second["project"] == p
    );
    assert_eq!(
        c.call(json!({"op":"project_next","after":second["project"]}))["type"],
        "end"
    );
    let key = Uuid::new_v4();
    let add =
        |project: &Value| json!({"op":"goal_add","project":project,"key":key,"objective":"task"});
    let id = c.call(add(&p))["goal"].as_i64().unwrap();
    assert_eq!(
        c.call(json!({"op":"goal_next","project":q,"after":0}))["type"],
        "end"
    );
    assert_eq!(c.call(add(&q))["duplicate"], false);
    assert_eq!(
        c.call(json!({"op":"goal_change","project":q,"goal":id,"action":"cancel"}))["code"],
        "unknown_task"
    );
    assert_eq!(
        c.call(json!({"op":"goal_event","project":q,"goal":id,"after":0}))["code"],
        "unknown_task"
    );
    assert_eq!(
        c.call(json!({"op":"goal_next","project":p,"after":0}))["state"],
        "queued"
    );
    assert_eq!(
        c.call(json!({"op":"goal_next","project":p,"after":id}))["type"],
        "end"
    );
}
