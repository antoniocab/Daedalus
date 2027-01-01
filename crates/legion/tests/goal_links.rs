use anyhow::Result;
use legion::{GoalError, ProjectData, Store, chat::Body};
use rusqlite::Connection;
use std::fs;
use uuid::Uuid;

#[test]
fn legacy_goals_get_stable_ids_without_rebinding_the_project() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("catalog");
    let mut store = Store::open(&db, dir.path())?;
    let id = store.project_id().to_string();
    for n in 0..30 {
        store.add(&format!("meta {n}"), None)?;
    }
    drop(store);
    Connection::open(&db)?.execute_batch(
        "DROP TRIGGER detach_goals; DROP TABLE goal_links; PRAGMA user_version=10;",
    )?;
    let store = Store::open(&db, dir.path())?;
    assert_eq!(id, store.project_id());
    let keys = store
        .list()?
        .iter()
        .map(|g| Ok(store.goal_status(g.id)?.uuid))
        .collect::<Result<std::collections::BTreeSet<_>>>()?;
    assert_eq!(keys.len(), 30);
    let status = store.goal_status(1)?;
    assert_eq!(status.thread, None);
    assert_eq!(status.objective, "meta 0");
    drop(store);
    assert_eq!(
        Store::open(&db, dir.path())?.goal_status(1)?.uuid,
        status.uuid
    );
    let copy = fs::read_dir(dir.path())?
        .flatten()
        .find(|f| f.file_name().to_string_lossy().contains("pre-v10"))
        .unwrap();
    assert_eq!(
        Connection::open(copy.path())?
            .pragma_query_value(None, "user_version", |r| r.get::<_, usize>(0))?,
        10
    );
    Ok(())
}

#[test]
fn origin_is_atomic_idempotent_and_portable_across_local_ids() -> Result<()> {
    let d = tempfile::tempdir()?;
    let [a, b, c, e] = ["a", "b", "c", "old"].map(|v| d.path().join(v));
    for root in [&a, &b, &c, &e] {
        fs::create_dir(root)?;
    }
    let mut s = Store::open(&d.path().join("a.db"), &a)?;
    let t = s.new_thread("uno".into(), None)?;
    let other = s.new_thread("dos".into(), None)?;
    let create = |s: &mut Store, thread| s.add_in_thread("same", "important", thread);
    assert!(
        matches!(create(&mut s,Some(Uuid::new_v4())),Err(e) if matches!(e.downcast_ref::<GoalError>(),Some(GoalError::UnknownThread)))
    );
    assert!(s.list()?.is_empty());
    let (goal, created) = create(&mut s, Some(t))?;
    assert!(created);
    assert!(!create(&mut s, Some(t))?.1);
    for changed in [Some(other), None] {
        assert!(
            matches!(create(&mut s,changed),Err(e) if matches!(e.downcast_ref::<GoalError>(),Some(GoalError::Conflict)))
        );
    }
    let status = s.goal_status(goal.id)?;
    let (_, data) = s.export(false)?.remove(0);
    let mut restored = Store::open(&d.path().join("b.db"), &b)?;
    restored.add("different", None)?;
    restored.import_into(Some(&c), &data, "new", false, || Ok(()))?;
    let local = restored.list()?[0].id;
    assert_ne!(local, goal.id);
    let copy = restored.goal_status(local)?;
    assert_eq!((copy.uuid, copy.thread), (status.uuid, Some(t)));
    assert!(restored.delete_thread(t).is_err());
    restored.change(local, legion::Transition::Cancel)?;
    restored.delete_thread(t)?;
    assert_eq!(restored.goal_status(local)?.thread, None);
    let mut legacy = serde_json::to_value(data)?;
    let g = legacy["goals"][0].as_object_mut().unwrap();
    g.remove("thread");
    g.remove("uuid");
    let old: ProjectData = serde_json::from_value(legacy)?;
    restored.import_into(Some(&e), &old, "old", true, || Ok(()))?;
    let old = restored.goal_status(restored.list()?[0].id)?;
    assert_ne!(old.uuid, status.uuid);
    assert_eq!(old.thread, None);
    Ok(())
}

#[test]
fn pending_goals_protect_their_thread_across_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("store");
    let mut store = Store::open(&db, dir.path())?;
    let t = store.new_thread("uno".into(), None)?;
    let other = store.new_thread("dos".into(), None)?;
    let stale = store.notebook(Some(t))?;
    let (goal, _) = store.add_in_thread("pending", "work", Some(t))?;
    assert!(store.delete_reviewed(t, &stale.confirmation, &[]).is_err());
    assert!(store.chat_append(t, &Body::Archive).is_err());
    store.chat_append(other, &Body::Archive)?;
    assert!(
        store
            .claim_cycle_in_thread("test", "archived", Some(other))
            .is_err()
    );
    store.change(goal.id, legion::Transition::Pause)?;
    drop(store);
    let mut store = Store::open(&db, dir.path())?;
    assert!(store.notebook(Some(t))?.active);
    assert!(store.chat_append(t, &Body::Archive).is_err());
    assert!(store.delete_thread(t).is_err());
    assert_eq!(store.goal_status(goal.id)?.thread, Some(t));
    store.change(goal.id, legion::Transition::Cancel)?;
    store.chat_append(t, &Body::Archive)?;
    store.chat_append(t, &Body::Unarchive)?;
    store.delete_thread(t)?;
    Ok(())
}
