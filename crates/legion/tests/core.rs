use anyhow::Result;
use legion::{Agent, Edge, Mode, Role, State, Store, Team, Transition};

#[test]
fn profiles_are_scoped_to_canonical_project_paths() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let db = a.path().join("test.db");
    let one = Store::open(&db, a.path())?;
    let two = Store::open(&db, b.path())?;
    assert_eq!(one.mode()?, None);
    one.set_mode(&Mode::Direct {
        native: None,
        agent: Agent::Claude,
    })?;
    two.set_mode(&Mode::Direct {
        native: None,
        agent: Agent::Codex,
    })?;
    drop(one);
    assert_eq!(
        Store::open(&db, &a.path().join("."))?
            .mode()?
            .unwrap()
            .direct_agent()?,
        Agent::Claude
    );
    assert_eq!(two.mode()?.unwrap().direct_agent()?, Agent::Codex);
    Ok(())
}

#[test]
fn team_respects_role_and_has_no_direct_fallback() -> Result<()> {
    let mut team = Team {
        default_worker: None,
        coordinator: "Cabra".into(),
        role: Role::CoordinateOnly,
        workers: vec!["cabra".into(), "X".into(), " x ".into()],
    };
    assert_eq!(team.eligible()?, ["x"]);
    team.role = Role::Participate;
    assert_eq!(team.eligible()?, ["x", "cabra"]);
    team.workers.clear();
    assert_eq!(team.eligible()?, ["cabra"]);
    team.role = Role::CoordinateOnly;
    assert!(team.eligible()?.is_empty());
    assert!(Mode::Team { team }.direct_agent().is_err());
    Ok(())
}

#[test]
fn queue_survives_restart_and_rejects_invalid_transitions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("test.db");
    let mut s = Store::open(&db, dir.path())?;
    assert!(s.add(" ", None).is_err());
    let id = s.add("reloj", Some("key"))?.id;
    assert_eq!(s.add("reloj", Some("key"))?.id, id);
    assert!(s.add("otra", Some("key")).is_err());
    assert_eq!(s.change(id, Transition::Pause)?.state, State::Paused);
    drop(s);
    let mut s = Store::open(&db, dir.path())?;
    assert_eq!(s.list()?[0].state, State::Paused);
    assert!(s.change(id, Transition::Pause).is_err());
    assert_eq!(s.change(id, Transition::Resume)?.state, State::Queued);
    assert_eq!(s.change(id, Transition::Cancel)?.state, State::Cancelled);
    assert!(s.change(id, Transition::Resume).is_err());
    assert_eq!(s.history(id)?.len(), 4);
    Ok(())
}

#[test]
fn duplicate_run_is_claimed_before_work_and_graph_is_bounded() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let db = a.path().join("test.db");
    let mut s = Store::open(&db, a.path())?;
    let mut other = Store::open(&db, a.path())?;
    let (g, new) = s.run_pilot("test", Some("1"), || {
        let (prior, claimed) = other.run_pilot("test", Some("1"), || panic!("duplicate"))?;
        assert!(!claimed);
        assert_eq!(prior.state, State::Running);
        Ok((
            "ok".into(),
            vec![Edge::new("x", "to", "y"), Edge::new("y", "to", "x")],
        ))
    })?;
    assert!(new);
    assert_eq!(g.state, State::Review);
    assert_eq!(s.memory(g.id, "x", 1)?.len(), 1);
    assert_eq!(s.memory(g.id, "x", 8)?.len(), 2);
    assert!(s.memory(g.id, "x", 9).is_err());
    let mut isolated = Store::open(&db, b.path())?;
    assert!(isolated.list()?.is_empty());
    assert!(isolated.history(g.id).is_err());
    assert!(isolated.change(g.id, Transition::Cancel).is_err());
    assert!(isolated.memory(g.id, "x", 8)?.is_empty());
    Ok(())
}

#[test]
fn failed_worker_records_error_without_automatic_retry() -> Result<()> {
    let a = tempfile::tempdir()?;
    let mut s = Store::open(&a.path().join("test.db"), a.path())?;
    assert!(
        s.run_pilot("test", Some("k"), || anyhow::bail!("fallo"))
            .is_err()
    );
    let (g, claimed) = s.run_pilot("test", Some("k"), || panic!("duplicate"))?;
    assert!(!claimed);
    assert_eq!(g.state, State::Failed);
    assert_eq!(s.history(g.id)?[1].detail, "fallo");
    Ok(())
}

#[test]
fn migrate_v1_preserves_evidence_and_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("v1.db");
    let old = rusqlite::Connection::open(&db)?;
    old.execute_batch(include_str!("../migrations/001.sql"))?;
    let project = dir.path().canonicalize()?;
    let path = project.to_str().unwrap();
    old.execute(
        "INSERT INTO goals(project,kind,objective,state) VALUES(?,'pilot','old','review')",
        [path],
    )?;
    old.execute(
        "INSERT INTO project_settings VALUES(?,?)",
        [path, r#"{"mode":"direct","agent":"claude"}"#],
    )?;
    old.execute_batch("INSERT INTO evidence VALUES(1,'x','y','z'); INSERT INTO events(goal,state,detail) VALUES(1,'review','old');")?;
    drop(old);
    assert!(
        matches!(Store::open(&db,&project),Err(e) if e.is::<legion::ProjectIdentityConflict>())
    );
    let mut store = Store::open_catalog(&db)?;
    let id = store.project_links()?[0].id;
    store.resolve_project(id, &project, legion::ProjectDecision::Bind)?;
    assert_eq!(store.history(1)?[0].detail, "old");
    assert_eq!(store.memory(1, "x", 1)?.len(), 1);
    assert_eq!(store.recall("x", 0, 10, 2048)?[0].goal, Some(1));
    assert_eq!(store.mode()?.unwrap().direct_agent()?, Agent::Claude);
    Ok(())
}

#[test]
fn effort_changes_are_atomic_across_two_stores() -> Result<()> {
    use legion::{Effort, effort::Levels};
    let project = tempfile::tempdir()?;
    let db = project.path().join("two-stores.sqlite3");
    let left = Store::open(&db, project.path())?;
    let right = Store::open(&db, project.path())?;
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let start = &barrier;
        let tasks = [
            (
                left,
                Levels {
                    effort: Some(Effort::High),
                    executor_effort: None,
                },
            ),
            (
                right,
                Levels {
                    effort: None,
                    executor_effort: Some(Effort::Low),
                },
            ),
        ]
        .map(|(mut store, change)| {
            scope.spawn(move || {
                start.wait();
                store.update_effort_policy(|policy| {
                    policy.manual.update(change, false);
                    Ok(())
                })
            })
        });
        for task in tasks {
            task.join().unwrap()?;
        }
        Ok::<(), anyhow::Error>(())
    })?;
    let mut store = Store::open(&db, project.path())?;
    let saved = store.effort_policy()?;
    assert_eq!(
        saved.manual,
        Levels {
            effort: Some(Effort::High),
            executor_effort: Some(Effort::Low)
        }
    );
    let failed = store.update_effort_policy(|policy| {
        policy.manual = Levels::default();
        anyhow::bail!("error de edición")
    });
    assert!(failed.is_err());
    assert_eq!(store.effort_policy()?, saved);
    Ok(())
}
