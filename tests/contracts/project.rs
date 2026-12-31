use super::*;

fn client(h: &Host, engine: &[&str]) -> Client {
    let mut c = h.raw();
    let ready = c.call(json!({"op":"negotiate","requested":{"engine":engine}}));
    assert_eq!(ready["type"], "ready");
    for name in engine {
        assert!(
            ready["granted"]["engine"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
    }
    c
}

fn open(c: &mut Client, root: &Path) -> Uuid {
    let reply = c.call(json!({"op":"project_open","root":root}));
    serde_json::from_value(reply["project"].clone()).unwrap()
}
fn memory(project: Uuid, operation: Value) -> Value {
    json!({"op":"memory","project":project,"operation":operation})
}
fn settings(project: Uuid, operation: Value) -> Value {
    json!({"op":"settings","project":project,"operation":operation})
}

#[test]
#[ignore = "Requiere procesos y sockets Unix"]
fn capabilities_are_independent_and_denial_never_opens_sqlite() {
    let h = host();
    let p = Uuid::new_v4();
    let remember = memory(
        p,
        json!({"action":"remember","source":"a","relation":"b","target":"c"}),
    );
    let get = settings(p, json!({"action":"get"}));
    assert_eq!(
        h.connect().call(remember.clone())["code"],
        "permission_denied"
    );
    assert_eq!(
        client(&h, &["workspace"]).call(get.clone())["code"],
        "permission_denied"
    );
    assert_eq!(
        client(&h, &["settings"]).call(remember.clone())["code"],
        "permission_denied"
    );
    let mut c = client(&h, &["memory"]);
    assert_eq!(c.call(get)["code"], "permission_denied");
    assert!(!h.dir.path().join("legion.sqlite3").exists());
    assert_eq!(c.call(remember)["code"], "unknown_project");
}

#[test]
#[ignore = "Requiere procesos y sockets Unix"]
fn graph_survives_restart_and_forget_is_scoped() {
    let mut h = host();
    let other = tempfile::tempdir().unwrap();
    let mut c = client(&h, &["workspace", "memory"]);
    let p = open(&mut c, h.dir.path());
    let q = open(&mut c, other.path());
    let remember = memory(
        p,
        json!({"action":"remember","source":"Daedalus","relation":"uses","target":"Legion"}),
    );
    let id = c.call(remember.clone())["id"].as_i64().unwrap();
    assert_eq!(c.call(remember)["id"], id);
    c.call(memory(
        p,
        json!({"action":"remember","source":"Legion","relation":"uses","target":"SQLite"}),
    ));
    let recall = |project, bytes: usize| {
        memory(
            project,
            json!({"action":"recall","query":"Daedalus","limit":10,"hops":1,"bytes":bytes}),
        )
    };
    let forget = |project| memory(project, json!({"action":"forget","id":id}));
    assert_eq!(c.call(forget(q))["code"], "invalid_request");
    assert_eq!(c.call(recall(q, 2048))["facts"], json!([]));
    h.restart();
    let mut c = client(&h, &["memory"]);
    assert_eq!(c.call(recall(p, 14001))["code"], "invalid_request");
    assert_eq!(c.call(recall(p, 2))["facts"], json!([]));
    let hits = c.call(recall(p, 2048));
    assert_eq!(hits["facts"].as_array().unwrap().len(), 2);
    assert_eq!(hits["facts"][1]["target"], "SQLite");
    assert_eq!(c.call(forget(p))["type"], "forgotten");
    assert_eq!(c.call(recall(p, 2048))["facts"], json!([]));
}

#[test]
#[ignore = "Requiere procesos y sockets Unix"]
fn modes_effort_and_validation_are_project_scoped() {
    let mut h = host();
    let other = tempfile::tempdir().unwrap();
    let mut c = client(&h, &["workspace", "settings"]);
    let p = open(&mut c, h.dir.path());
    let q = open(&mut c, other.path());
    let get = |project| settings(project, json!({"action":"get"}));
    let set = |value: Value| settings(p, json!({"action":"set_mode","value":value}));
    let native = json!({"model":"opus","executor":"sonnet","role":"coordinate_only","effort":"high","executor_effort":"low"});
    let mode = json!({"mode":"direct","agent":"claude","native":native});
    let policy = json!({"automatic":true,"levels":["low","medium","high"],"executor_levels":[null,"low","medium"],"manual":{"effort":"high","executor_effort":null}});
    assert_eq!(c.call(set(mode.clone()))["type"], "saved");
    assert_eq!(
        c.call(settings(p, json!({"action":"set_effort","value":policy})))["type"],
        "saved"
    );
    assert_eq!(
        c.call(set(
            json!({"mode":"direct","agent":"codex","native":native})
        ))["code"],
        "invalid_request"
    );
    h.restart();
    let mut c = client(&h, &["settings"]);
    let saved = c.call(get(p));
    assert_eq!(saved["mode"], mode);
    assert_eq!(saved["effort"], policy);
    let untouched = c.call(get(q));
    assert_eq!(untouched["mode"], Value::Null);
    assert_eq!(untouched["effort"]["automatic"], false);
    let team = json!({"mode":"team","team":{"coordinator":"opencode","role":"participate","workers":["claude","codex"]}});
    assert_eq!(c.call(set(team.clone()))["type"], "saved");
    assert_eq!(c.call(get(p))["mode"], team);
    let mut mixed = team.clone();
    mixed["team"]["coordinator"] = json!("  OpenCode ");
    mixed["team"]["workers"] = json!([" Claude ", "CODEX"]);
    mixed["team"]["default_worker"] = json!(" CoDeX ");
    assert_eq!(c.call(set(mixed.clone()))["type"], "saved");
    mixed["team"]["default_worker"] = json!("  unknown ");
    assert_eq!(c.call(set(mixed))["code"], "invalid_request");
    let mut expected = team;
    expected["team"]["default_worker"] = json!("codex");
    assert_eq!(c.call(get(p))["mode"], expected);
    assert_eq!(c.call(get(p))["effort"], policy);
}

#[test]
fn rejects_malformed_effort_before_dispatch() {
    let value = json!({"automatic":true,"levels":["low","high"],"manual":{}});
    let request = settings(Uuid::new_v4(), json!({"action":"set_effort","value":value}));
    assert!(serde_json::from_value::<legion_protocol::Command>(request).is_err());
}

#[test]
#[ignore = "Requiere procesos y sockets Unix"]
fn stale_effort_edit_cannot_overwrite_another_client() {
    let h = host();
    let mut c = client(&h, &["workspace", "settings"]);
    let mut other = client(&h, &["settings"]);
    let p = open(&mut c, h.dir.path());
    let get = settings(p, json!({"action":"get"}));
    let original = c.call(get.clone())["effort"].clone();
    let mut updated = original.clone();
    updated["automatic"] = json!(true);
    let edit = settings(
        p,
        json!({"action":"compare_effort","expected":original,"value":updated}),
    );
    assert_eq!(c.call(edit)["type"], "saved");
    let stale = settings(
        p,
        json!({"action":"compare_effort","expected":original,"value":original}),
    );
    assert_eq!(other.call(stale)["code"], "task_conflict");
    assert_eq!(other.call(get)["effort"], updated);
}

#[test]
#[ignore = "Requiere la CLI y el socket local"]
fn cli_and_protocol_share_project_contract() {
    let h = host();
    let mut c = client(&h, &["workspace", "memory"]);
    let p = open(&mut c, h.dir.path());
    let other = tempfile::tempdir().unwrap();
    let q = open(&mut c, other.path());
    let run = |args: &[&str]| cli::run(&h, args);
    run(&["remember", "Daedalus", "uses", "Legion"]);
    let recall = |project| {
        memory(
            project,
            json!({"action":"recall","query":"Daedalus","limit":10,"hops":1,"bytes":2048}),
        )
    };
    let facts = run(&["recall", "Daedalus"]);
    assert_eq!(facts.as_array().unwrap().len(), 1);
    assert_eq!(c.call(recall(p))["facts"], facts);
    assert_eq!(c.call(recall(q))["facts"], json!([]));
    let goal = run(&["goal", "add", "demo", "--key", "same"])["id"].clone();
    let create = |objective: &str| json!({"op":"goal_create","project":p,"key":"same","objective":objective});
    let duplicate = c.call(create("demo"));
    assert_eq!(duplicate["goal"], goal);
    assert_eq!(duplicate["duplicate"], true);
    assert_eq!(c.call(create("other"))["code"], "task_conflict");
    let conflict = cli::cli(&h)
        .args(["goal", "add", "other", "--key", "same"])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("task_conflict"));
    let cancelled = c.call(json!({"op":"goal_change","project":p,"goal":goal,"action":"cancel"}));
    assert_eq!(cancelled["state"], "cancelled");
    assert_eq!(run(&["goal", "list"])[0]["state"], cancelled["state"]);
    assert_eq!(
        run(&["history", &goal.to_string()])
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
#[ignore = "Unix sockets and temporary profile"]
fn conversation_memory_requires_both_capabilities_and_a_fresh_review() {
    let h = host();
    let other = tempfile::tempdir().unwrap();
    let mut c = client(&h, &["workspace", "chat", "memory"]);
    let p = open(&mut c, h.dir.path());
    let q = open(&mut c, other.path());
    let t=c.call(json!({"op":"chat","project":p,"operation":{"action":"create","title":"review"}}))["thread"].clone();
    assert!(t.is_string());
    let notebook = json!({"action":"notebook","thread":t});
    let view = c.call(memory(p, notebook.clone()));
    assert_eq!(view["type"], "notebook", "{view}");
    for cap in ["chat", "memory"] {
        assert_eq!(
            client(&h, &[cap]).call(memory(p, notebook.clone()))["code"],
            "permission_denied"
        );
    }
    assert_eq!(
        c.call(memory(q, notebook.clone()))["code"],
        "unknown_thread"
    );
    let add = json!({"action":"decide","thread":t,"source":"Editor","relation":"uses","target":"Rust","pending":false});
    assert_eq!(c.call(memory(q, add.clone()))["code"], "unknown_thread");
    let id = c.call(memory(p, add))["id"].clone();
    let delete = |proof: &Value| json!({"action":"delete_thread","thread":t,"confirmation":proof,"keep":[id]});
    assert_eq!(
        c.call(memory(p, delete(&view["confirmation"])))["code"],
        "task_conflict"
    );
    let now = c.call(memory(p, notebook.clone()));
    assert_eq!(now["decisions"][0]["id"], id);
    assert_eq!(
        c.call(memory(q, delete(&now["confirmation"])))["code"],
        "unknown_thread"
    );
    assert_eq!(
        c.call(memory(p, delete(&now["confirmation"])))["type"],
        "saved"
    );
    assert_eq!(c.call(memory(p, notebook))["code"], "unknown_thread");
    let all = json!({"action":"notebook"});
    assert_eq!(c.call(memory(p, all.clone()))["decisions"][0]["id"], id);
    assert_eq!(c.call(memory(q, all))["decisions"], json!([]));
}

#[test]
#[ignore = "Unix sockets and delayed local echo"]
fn thread_deletion_waits_for_cancelled_worker() {
    let h = paced_host(300);
    let mut c = client(&h, &["workspace", "chat", "memory"]);
    let p = open(&mut c, h.dir.path());
    let t=c.call(json!({"op":"chat","project":p,"operation":{"action":"create","title":"active"}}))["thread"].clone();
    let key = Uuid::new_v4();
    let chat = |op: Value| json!({"op":"chat","project":p,"operation":op});
    let notebook = memory(p, json!({"action":"notebook","thread":t}));
    let delete = |view: &Value| {
        memory(
            p,
            json!({"action":"delete_thread","thread":t,"confirmation":view["confirmation"],"keep":[]}),
        )
    };
    let ack = c.call(chat(
        json!({"action":"send_local","thread":t,"key":key,"text":"working"}),
    ));
    assert_eq!(ack["type"], "chat_accepted");
    let start = c.call(notebook.clone());
    assert_eq!(start["request_key"], json!(key));
    assert_eq!(c.call(delete(&start))["code"], "invalid_transition");
    assert_eq!(
        c.call(chat(json!({"action":"cancel","thread":t,"key":key})))["type"],
        "saved"
    );
    for _ in 0..100 {
        let view = c.call(notebook.clone());
        if view["active"] == false {
            assert_eq!(c.call(delete(&view))["type"], "saved");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("cancelled worker still active");
}
