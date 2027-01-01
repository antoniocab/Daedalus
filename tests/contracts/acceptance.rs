//! D-018.5: only the encrypted package and the separately stored key survive the move.
use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

fn call(root: &Path, project: &str, args: &[&str], ok: bool) -> String {
    let output =
        Command::new(Path::new(env!("CARGO_BIN_EXE_legion-host")).with_file_name("legion"))
            .env("HOME", root)
            .arg("--db")
            .arg(root.join("legion.sqlite3"))
            .arg("--project")
            .arg(root.join(project))
            .args(args)
            .output()
            .unwrap();
    assert_eq!(
        output.status.success(),
        ok,
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}
fn json(root: &Path, project: &str, args: &[&str]) -> Value {
    serde_json::from_str(&call(root, project, args, true)).unwrap()
}
fn installation() -> tempfile::TempDir {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    for p in ["alpha", "beta"] {
        fs::create_dir(dir.path().join(p)).unwrap();
    }
    dir
}

#[test]
#[ignore = "CLI, Git, Gitleaks and Unix sockets. No model accounts."]
fn encrypted_move_retains_sources_and_cursors_without_mixing_projects() {
    let vault = tempfile::tempdir().unwrap();
    let keys = tempfile::tempdir().unwrap();
    let key = keys.path().join("test.key");
    let key = key.to_str().unwrap();
    let origin = installation();
    let root = origin.path();
    let mut snapshots = vec![];
    for (name, marker) in [("alpha", "LaberintoAzul"), ("beta", "AlaDorada")] {
        // Both projects use the same path and query but have different evidence.
        call(
            root,
            name,
            &["remember", "src/reloj.rs", "verificado", marker],
            true,
        );
        let id = json(root, name, &["thread", "new", "Cabra"]);
        let t = id.as_str().unwrap();
        call(
            root,
            name,
            &["thread", "send", t, "¿Qué se probó?", "--recall", "reloj"],
            true,
        );
        call(
            root,
            name,
            &["thread", "draft", t, "continuar", "--attach", "notes.md"],
            true,
        );
        let branch = json(root, name, &["thread", "fork", t, "Rama"]);
        let b = branch.as_str().unwrap();
        call(root, name, &["thread", "compact", b, "resumen"], true);
        call(root, name, &["thread", "archive", b], true);
        let s = json(root, name, &["thread", "resume", t]);
        let sources = &s["events"][1]["body"]["sources"];
        assert_eq!(sources.as_array().unwrap().len(), 1);
        assert_eq!(sources[0]["source"], "src/reloj.rs");
        assert_eq!(sources[0]["target"], marker);
        assert_eq!(s["draft"]["attachments"][0], "notes.md");
        let fork = json(root, name, &["thread", "resume", b]);
        assert_eq!(fork["archived"], true);
        snapshots.push((name, marker, s, fork));
    }
    call(root, "alpha", &["backup", "keygen", key], true);
    call(
        root,
        "alpha",
        &[
            "backup",
            "create",
            vault.path().to_str().unwrap(),
            "--all",
            "--key-file",
            key,
        ],
        true,
    );
    let package = fs::read_dir(vault.path())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "daedalus"))
        .unwrap();
    origin.close().unwrap();
    let package = package.to_str().unwrap();
    let clean = installation();
    let root = clean.path();
    let inventory = json(
        root,
        "alpha",
        &["backup", "inspect", package, "--key-file", key],
    );
    let projects = inventory["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 2);
    assert!(!root.join("legion.sqlite3").exists());
    for (name, _, _, _) in &snapshots {
        let entry = projects.iter().find(|p| p["name"] == *name).unwrap();
        assert_eq!(entry["threads"], 2);
        let args = [
            "backup",
            "restore",
            package,
            "--key-file",
            key,
            "--id",
            entry["uuid"].as_str().unwrap(),
        ];
        call(root, name, &args, true);
        assert!(call(root, name, &args, true).contains("ya importada"));
    }
    let (child, ticket) = launch(root);
    let h = Host {
        dir: clean,
        child,
        ticket,
    };
    let root = h.dir.path();
    for (i, (name, marker, s, fork)) in snapshots.iter().enumerate() {
        let (_, foreign, other, _) = &snapshots[1 - i];
        let t = s["id"].as_str().unwrap();
        let b = fork["id"].as_str().unwrap();
        // The entire conversation is portable. The write token belongs to this installation.
        let check_restore = |thread: &str, before: &Value| {
            let restored = json(root, name, &["thread", "resume", thread]);
            let revision: Uuid =
                serde_json::from_value(restored["draft_revision"].clone()).unwrap();
            assert!(!revision.is_nil());
            assert_ne!(before["draft_revision"], restored["draft_revision"]);
            let mut expected = before.clone();
            expected["draft_revision"] = json!(revision);
            assert_eq!(restored, expected);
            restored
        };
        let restored_thread = check_restore(t, s);
        let restored_fork = check_restore(b, fork);
        let stale = s["draft_revision"].as_str().unwrap();
        call(
            root,
            name,
            &["thread", "draft", t, "late", "--revision", stale],
            false,
        );
        assert_eq!(json(root, name, &["thread", "resume", t]), restored_thread);
        assert_eq!(json(root, name, &["thread", "list", "--archived"])[0][0], b);
        let facts = json(root, name, &["recall", "reloj"]);
        assert_eq!(facts.as_array().unwrap().len(), 1);
        assert_eq!(facts[0]["target"], *marker);
        assert_eq!(json(root, name, &["recall", foreign]), json!([]));
        call(
            root,
            name,
            &["thread", "resume", other["id"].as_str().unwrap()],
            false,
        );
        let cursor = s["last_seq"].as_i64().unwrap();
        let ack = json(root, name, &["thread", "send", t]);
        assert_eq!(ack["seq"], cursor + 1);
        let stream = call(
            root,
            name,
            &["thread", "watch", t, "--after", &cursor.to_string()],
            true,
        );
        let events = stream
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        let uuid = &projects.iter().find(|p| p["name"] == *name).unwrap()["uuid"];
        assert_eq!(events.len(), 4);
        for (n, e) in events.iter().enumerate() {
            assert_eq!(e["project"], *uuid);
            assert_eq!(e["thread"], t);
            assert_eq!(e["seq"], cursor + 1 + n as i64);
        }
        assert_eq!(events[2]["body"]["text"], "continuar");
        assert_eq!(events[3]["body"]["kind"], "completed");
        assert_eq!(json(root, name, &["thread", "resume", b]), restored_fork);
    }
}

#[test]
#[ignore = "CLI and temporary database, offline Cabra"]
fn bounded_preview_keeps_whole_turns_and_respects_context_boundaries() {
    let dir = installation();
    let r = dir.path();
    let id = json(r, "alpha", &["thread", "new", "context"]);
    let t = id.as_str().unwrap();
    let preview = || {
        let raw = call(
            r,
            "alpha",
            &["thread", "send", t, "next", "--history", "--preview"],
            true,
        );
        let prompt: Value = serde_json::from_str(raw.split_once('\n').unwrap().1).unwrap();
        prompt["history"].clone()
    };
    for n in 0..3 {
        let text = format!("{n}{}", "á".repeat(1800));
        call(r, "alpha", &["thread", "send", t, &text], true);
    }
    let cursor = json(r, "alpha", &["thread", "resume", t, "--limit", "1"])["last_seq"]
        .as_i64()
        .unwrap();
    let history = preview();
    assert!(serde_json::to_vec(&history).unwrap().len() <= 16384);
    assert_eq!(history.as_array().unwrap().len(), 4);
    for (n, pair) in history
        .as_array()
        .unwrap()
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
    {
        assert_eq!(pair[0][0], "user");
        assert_eq!(pair[1][0], "assistant");
        assert!(
            pair[0][1]
                .as_str()
                .unwrap()
                .starts_with(&(n + 1).to_string())
        );
        assert!(
            pair[1][1]
                .as_str()
                .unwrap()
                .ends_with(pair[0][1].as_str().unwrap())
        );
    }
    call(r, "alpha", &["thread", "compact", t, "solo resumen"], true);
    assert_eq!(preview(), json!([["summary", "solo resumen"]]));
    call(r, "alpha", &["thread", "clear", t], true);
    assert_eq!(preview(), json!([]));
    let page = json(
        r,
        "alpha",
        &["thread", "resume", t, "--after", &cursor.to_string()],
    );
    assert_eq!(page["last_seq"], cursor + 2);
    assert_eq!(page["events"][0]["body"]["kind"], "compact");
    assert_eq!(page["events"][1]["body"]["kind"], "clear");
}

#[test]
#[ignore = "Unix sockets and offline chat history"]
fn long_thread_pages_cross_restart_without_splitting_context() {
    use legion::{
        Store,
        chat::{Body, Draft},
    };
    let dir = installation();
    let root = dir.path();
    let mut store = Store::open(&root.join("legion.sqlite3"), &root.join("alpha")).unwrap();
    let t = store.new_thread("extenso".into(), None).unwrap();
    let begin = |n: usize| Body::User {
        request: Uuid::new_v4(),
        provider: "cabra".into(),
        message: Draft {
            text: n.to_string(),
            attachments: vec![],
        },
        history: false,
        shared_files: false,
        context_digest: None,
        revision: None,
    };
    store.chat_append(t, &begin(0)).unwrap();
    for _ in 0..512 {
        store
            .chat_append(t, &Body::Delta { text: "x".into() })
            .unwrap();
    }
    store.chat_append(t, &Body::Completed).unwrap();
    // Fragment count must never split or discard an otherwise small exchange.
    let mut expected = vec![
        ("user".to_owned(), "0".to_owned()),
        ("assistant".to_owned(), "x".repeat(512)),
    ];
    assert_eq!(store.chat_history(t).unwrap(), expected);
    for n in 1..=4 {
        store.chat_append(t, &begin(n)).unwrap();
        store
            .chat_append(
                t,
                &Body::Delta {
                    text: format!("A{n}"),
                },
            )
            .unwrap();
        store.chat_append(t, &Body::Completed).unwrap();
    }
    for n in 1..=4 {
        expected.push(("user".to_owned(), n.to_string()));
        expected.push(("assistant".to_owned(), format!("A{n}")));
    }
    assert_eq!(store.chat_history(t).unwrap(), expected);
    drop(store);
    let (child, ticket) = launch(root);
    let mut h = Host { dir, child, ticket };
    let mut cursor = 0;
    for page in 0..9 {
        if page == 4 {
            h.restart();
        }
        let response = json(
            h.dir.path(),
            "alpha",
            &[
                "thread",
                "resume",
                &t.to_string(),
                "--after",
                &cursor.to_string(),
                "--limit",
                "61",
            ],
        );
        assert_eq!(response["last_seq"], 526);
        let entries = response["events"].as_array().unwrap();
        assert_eq!(entries.len(), if page == 8 { 38 } else { 61 });
        for e in entries {
            cursor += 1;
            assert_eq!(e["seq"], cursor);
        }
    }
    assert_eq!(cursor, 526);
    let empty = json(
        h.dir.path(),
        "alpha",
        &["thread", "resume", &t.to_string(), "--after", "526"],
    );
    assert_eq!(empty["events"], json!([]));
}
