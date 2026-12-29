use anyhow::Result;
use legion::Store;
use std::fs;
use uuid::Uuid;

#[test]
fn replaced_directory_cannot_inherit_history() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("repo");
    let db = tmp.path().join("catalog.db");
    fs::create_dir(&root)?;
    let mut store = Store::open(&db, &root)?;
    let id = store.project_id().parse()?;
    store.add("anterior", None)?;
    fs::rename(&root, tmp.path().join("moved"))?;
    fs::create_dir(&root)?;
    assert!(Store::open(&db, &root).is_err());
    assert!(store.register_project(&root).is_err());
    assert!(store.project_id().is_empty());
    assert!(store.select_project(id).is_err());
    assert!(store.add("sin raíz", None).is_err());
    Ok(())
}

#[test]
fn catalog_without_a_selection_rejects_writes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = Store::open_catalog(&tmp.path().join("db"))?;
    let id = s.register_project(tmp.path())?;
    assert!(s.select_project(id)?);
    let sibling = tmp.path().join("neighbor");
    fs::create_dir(&sibling)?;
    s.register_project(&sibling)?;
    assert_eq!(s.project_id(), id.to_string());
    assert!(!s.select_project(Uuid::new_v4())?);
    assert!(s.add("sin proyecto", None).is_err());
    assert!(s.remember("A", "usa", "B").is_err());
    assert!(s.set_effort_policy(&Default::default()).is_err());
    assert!(s.update_effort_policy(|_| panic!("unselected")).is_err());
    assert!(s.set_delegation_policy("auto").is_err());
    assert!(
        s.set_mode(&legion::Mode::Direct {
            agent: legion::Agent::Claude,
            native: None
        })
        .is_err()
    );
    assert!(s.new_thread("huérfano".into(), None).is_err());
    Ok(())
}

use legion::{LinkStatus, ProjectDecision::*, ProjectIdentityConflict};
use rusqlite::Connection;

#[test]
fn separate_then_locate_preserves_both_histories() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("catalog.db");
    let a = dir.path().join("repo");
    let moved = dir.path().join("moved");
    fs::create_dir(&a)?;
    let mut store = Store::open(&db, &a)?;
    let old = store.project_id().parse()?;
    let goal = store.add("solo A", Some("k"))?;
    store.remember("A", "usa", "Legion")?;
    let thread = store.new_thread("antiguo".into(), None)?;
    store.set_delegation_policy("auto")?;
    store.set_mode(&legion::Mode::Direct {
        agent: legion::Agent::Claude,
        native: None,
    })?;
    assert_eq!(fs::read_dir(&a)?.count(), 0);
    fs::write(a.join("README"), "edit")?;
    assert_eq!(Store::open(&db, &a)?.project_id(), store.project_id());
    assert!(store.resolve_project(old, &a, Separate).is_err());
    fs::rename(&a, &moved)?;
    assert!(Store::open(&db, &moved).is_err());
    fs::create_dir(&a)?;
    assert_eq!(store.project_links()?[0].status, LinkStatus::Replaced);
    assert!(store.resolve_project(old, &moved, Bind).is_err());
    let new = store.resolve_project(old, &a, Separate)?;
    assert_ne!(new, old);
    assert!(store.list()?.is_empty());
    assert!(store.history(goal.id).is_err());
    assert!(store.recall("Legion", 1, 10, 1024)?.is_empty());
    assert!(store.threads()?.is_empty());
    assert!(store.session(thread).is_err());
    assert!(store.mode()?.is_none());
    assert_eq!(store.delegation_policy()?, "manual");
    store.add("solo B", Some("k"))?;
    store.remember("B", "usa", "Legion")?;
    assert!(store.export(true).is_err());
    assert_eq!(store.export(false)?.len(), 1);
    assert!(store.select_project(old).is_err());
    assert!(store.resolve_project(old, &a, Move).is_err());
    assert_eq!(store.resolve_project(old, &moved, Move)?, old);
    assert_eq!(store.list()?[0].objective, "solo A");
    assert_eq!(store.threads()?[0].0, thread);
    assert_eq!(store.recall("Legion", 1, 10, 1024)?.len(), 1);
    assert_eq!(store.export(true)?.len(), 2);
    drop(store);
    assert_eq!(Store::open(&db, &a)?.list()?[0].objective, "solo B");
    for (root, source) in [(&a, "B"), (&moved, "A")] {
        let facts = Store::open(&db, root)?.recall("Legion", 1, 10, 1024)?;
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].source, source);
    }
    Ok(())
}

#[test]
fn legacy_v9_is_not_bound_by_first_open_and_backup_is_kept() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("db");
    let mut s = Store::open(&db, dir.path())?;
    let id = s.project_id().parse()?;
    s.add("antes", None)?;
    drop(s);
    Connection::open(&db)?.execute_batch(
        "PRAGMA foreign_keys=OFF;
        CREATE TABLE old(id TEXT PRIMARY KEY NOT NULL, root TEXT NOT NULL UNIQUE,
          imported TEXT,approval_salt TEXT NOT NULL DEFAULT '');
        INSERT INTO old SELECT id,root,imported,approval_salt FROM projects;
        DROP TABLE projects; ALTER TABLE old RENAME TO projects; PRAGMA user_version=9;",
    )?;
    for _ in 0..2 {
        assert!(matches!(Store::open(&db,dir.path()),Err(e) if e.is::<ProjectIdentityConflict>()));
    }
    let mut store = Store::open_catalog(&db)?;
    assert_eq!(store.project_links()?[0].status, LinkStatus::Unverified);
    assert!(store.next_project(None)?.is_none());
    assert!(store.select_project(id).is_err());
    assert!(store.list().is_err());
    assert!(
        store
            .resolve_project(Uuid::new_v4(), dir.path(), Bind)
            .is_err()
    );
    store.resolve_project(id, dir.path(), Bind)?;
    assert_eq!(Store::open(&db, dir.path())?.list()?[0].objective, "antes");
    let copies = fs::read_dir(dir.path())?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("pre-v9"))
        .collect::<Vec<_>>();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        Connection::open(copies[0].path())?
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?,
        9
    );
    Ok(())
}

#[test]
fn portable_restore_rebinds_destination_only() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    fs::create_dir(&from)?;
    fs::create_dir(&to)?;
    let mut s = Store::open(&dir.path().join("a.db"), &from)?;
    s.add("restaurado", None)?;
    let (_, data) = s.export(false)?.remove(0);
    let json = serde_json::to_string(&data)?;
    assert!(!json.contains("binding") && !json.contains(dir.path().to_str().unwrap()));
    let db = dir.path().join("b.db");
    let mut b = Store::open_catalog(&db)?;
    b.import_into(Some(&to), &data, "fixture", false, || Ok(()))?;
    assert_eq!(Store::open(&db, &to)?.project_id(), s.project_id());
    fs::rename(&to, dir.path().join("saved"))?;
    fs::create_dir(&to)?;
    assert!(b.list().is_err());
    assert!(b.export(true).is_err());
    assert!(
        b.import_into(Some(&to), &data, "fixture", false, || Ok(()))
            .is_err()
    );
    assert!(Store::open(&db, &to).is_err());
    Ok(())
}

#[test]
fn recovery_restores_selection_even_on_error() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("db");
    let other = dir.path().join("other");
    fs::create_dir(&other)?;
    let mut a = Store::open(&db, dir.path())?;
    let id = a.project_id().to_owned();
    let mut b = Store::open(&db, &other)?;
    b.claim_host_cycle("host-v1:test", "key")?;
    let conn = Connection::open(&db)?;
    conn.execute_batch(
        "CREATE TRIGGER stop BEFORE INSERT ON events BEGIN SELECT RAISE(ABORT,'stop'); END;",
    )?;
    assert!(a.recover_host_cycles().is_err());
    assert_eq!(a.project_id(), id);
    conn.execute_batch("DROP TRIGGER stop;")?;
    a.recover_host_cycles()?;
    assert_eq!(a.project_id(), id);
    assert!(a.list()?.is_empty());
    assert_eq!(b.list()?[0].state, legion::State::Failed);
    Ok(())
}

#[test]
fn rebind_revokes_approval_holds_wakeups_and_preserves_uncertain_work_atomically() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("db");
    let root = dir.path().join("repo");
    fs::create_dir(&root)?;
    let mut store = Store::open(&db, &root)?;
    let id = store.project_id().parse()?;
    let salt = store.approval_salt()?;
    let pending = store
        .run_cycle("one", "1", |_| Ok(("review".into(), vec![])))?
        .0
        .id;
    let uncertain = store
        .run_cycle("two", "2", |_| Ok(("review".into(), vec![])))?
        .0
        .id;
    let paused = store.add("wait", None)?.id;
    store.change(paused, legion::Transition::Pause)?;
    let conn = Connection::open(&db)?;
    conn.execute(
        "INSERT INTO cycle_intents VALUES(?,'a',NULL),(?,'b','digest')",
        [pending, uncertain],
    )?;
    conn.execute(
        "INSERT INTO cycle_checkpoints VALUES(?,'quota',NULL)",
        [paused],
    )?;
    conn.execute(
        "INSERT INTO quota_schedule(goal,wake) VALUES(?,123)",
        [paused],
    )?;
    fs::rename(&root, dir.path().join("old"))?;
    fs::create_dir(&root)?;
    conn.execute_batch(
        "CREATE TRIGGER stop BEFORE INSERT ON events BEGIN SELECT RAISE(ABORT,'stop'); END;",
    )?;
    assert!(store.resolve_project(id, &root, Bind).is_err());
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM cycle_intents", [], |r| r
            .get::<_, usize>(0))?,
        2
    );
    assert!(store.select_project(id).is_err());
    conn.execute_batch("DROP TRIGGER stop")?;
    store.resolve_project(id, &root, Bind)?;
    assert_ne!(store.approval_salt()?, salt);
    assert!(!store.goal_status(pending)?.approved);
    assert!(store.goal_status(uncertain)?.applying);
    let status = store.goal_status(paused)?;
    assert_eq!(status.phase.as_deref(), Some("quota_hold"));
    assert!(status.retry_at.is_none());
    Ok(())
}
