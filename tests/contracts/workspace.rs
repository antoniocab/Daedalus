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

#[test]
#[ignore = "Requiere sockets Unix y procesos locales"]
fn replacement_blocks_old_and_new_clients_and_survives_restart() {
    let mut h = host();
    let root = h.dir.path().join("a");
    let moved = h.dir.path().join("moved");
    let other = h.dir.path().join("b");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&other).unwrap();
    let session = |h: &Host| {
        let mut c = h.raw();
        assert_eq!(c.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat","memory","settings"]}}))["type"],"ready");
        c
    };
    let mut c = session(&h);
    let open = json!({"op":"project_open","root":root});
    let a = c.call(open.clone())["project"].clone();
    let b = c.call(json!({"op":"project_open","root":other}))["project"].clone();
    let add = json!({"op":"goal_add","project":a,"key":Uuid::new_v4(),"objective":"A only"});
    assert!(c.call(add.clone())["goal"].is_number());
    let thread = c.call(streaming::chat(
        &a,
        json!({"action":"create","title":"A only"}),
    ))["thread"]
        .clone();
    assert!(thread.is_string());
    let info = streaming::chat(&a, json!({"action":"info","thread":thread}));
    let remember = json!({"op":"memory","project":a,"operation":{"action":"remember","source":"A","relation":"uses","target":"Legion"}});
    assert!(c.call(remember)["id"].is_number());
    let recall = json!({"op":"memory","project":a,"operation":{"action":"recall","query":"Legion","limit":10,"hops":1,"bytes":2048}});
    let settings = json!({"op":"settings","project":a,"operation":{"action":"get"}});
    std::fs::rename(&root, &moved).unwrap();
    std::fs::create_dir(&root).unwrap();
    for restart in [false, true] {
        if restart {
            h.restart();
            c = session(&h);
        }
        for request in [
            open.clone(),
            info.clone(),
            recall.clone(),
            settings.clone(),
            add.clone(),
            json!({"op":"goal_next","project":a,"after":0}),
            json!({"op":"project_open","root":moved}),
        ] {
            assert_eq!(c.call(request)["code"], "project_identity_conflict");
        }
        assert_eq!(
            connect(&h).call(open.clone())["code"],
            "project_identity_conflict"
        );
        assert_eq!(
            c.call(json!({"op":"project_next","after":null}))["project"],
            b
        );
        assert!(
            c.call(json!({"op":"goal_add","project":b,"key":Uuid::new_v4(),"objective":"B only"}))
                ["goal"]
                .is_number()
        );
    }
    std::fs::rename(&root, h.dir.path().join("new")).unwrap();
    std::fs::rename(&moved, &root).unwrap();
    assert_eq!(c.call(open)["project"], a);
    assert_eq!(c.call(add)["duplicate"], true);
    assert_eq!(c.call(info)["thread"], thread);
    assert_eq!(c.call(recall)["facts"][0]["source"], "A");
}
