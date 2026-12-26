use super::*;
use Decision::*;
fn pool(account: &str) -> Pool {
    Pool {
        provider: "mock".into(),
        account: account.into(),
        group: "all".into(),
    }
}
fn refresh(name: &str, at: u64, used: u16) -> Action {
    let duration = if name == "5h" { 18000 } else { 604800 };
    Action::Refresh {
        name: name.into(),
        window: Window {
            duration,
            observed_at: at,
            reset_at: at + duration,
            ttl: duration,
            used,
            source: Source::Observed,
        },
    }
}
fn reserve(key: &str, priority: Priority) -> Action {
    Action::Reserve {
        request: Request {
            key: key.into(),
            instance: Instance {
                id: key.into(),
                project: format!("project-{key}"),
                model: format!("model-{key}"),
                role: "worker".into(),
            },
            priority,
            cost: 500,
        },
    }
}
#[test]
fn first_use_does_not_refill_the_week() {
    let mut db = Connection::open_in_memory().unwrap();
    let mut step = |t, a| apply(&mut db, &pool("shared"), t, a).unwrap();
    let auto = || reserve("job", Priority::Important);
    assert_eq!(step(171, auto()).decision, Unknown);
    step(
        171,
        Action::Expect {
            name: "weekly".into(),
        },
    );
    step(171, refresh("5h", 171, 5000));
    assert_eq!(step(171, auto()).decision, Unknown);
    step(171, refresh("weekly", 171, 10000));
    assert_eq!(step(18171, auto()).decision, Stale);
    step(18171, refresh("5h", 18171, 0));
    assert_eq!(step(18171, auto()).decision, Insufficient);
    step(604971, refresh("weekly", 604971, 0));
    assert_eq!(step(604971, auto()).decision, Stale);
    step(604971, refresh("5h", 604971, 0));
    assert_eq!(step(604971, auto()).decision, Granted);
    assert_eq!(step(604971, auto()).decision, Duplicate);
}
#[test]
fn race_restart_and_isolated_account() -> Result<()> {
    use std::sync::{Arc, Barrier};
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("test.db");
    let mut db = Connection::open(&path)?;
    for account in ["a", "b"] {
        apply(&mut db, &pool(account), 1, refresh("5h", 1, 8500))?;
    }
    drop(db);
    let barrier = Arc::new(Barrier::new(2));
    let threads = ["alice", "bob"].map(|key| {
        let gate = barrier.clone();
        let file = path.clone();
        std::thread::spawn(move || {
            let mut db = Connection::open(file).unwrap();
            gate.wait();
            (
                key,
                apply(&mut db, &pool("a"), 2, reserve(key, Priority::Important))
                    .unwrap()
                    .decision,
            )
        })
    });
    let mut out = threads.map(|t| t.join().unwrap());
    out.sort_by_key(|(_, d)| *d != Granted);
    assert_eq!(out[0].1, Granted);
    assert_eq!(out[1].1, Protected);
    let mut db = Connection::open(path)?;
    let key = out[0].0;
    assert_eq!(
        apply(&mut db, &pool("a"), 3, reserve(key, Priority::Important))?.decision,
        Duplicate
    );
    assert_eq!(
        apply(&mut db, &pool("a"), 3, Action::Status)?.available,
        Some(1000)
    );
    assert_eq!(
        apply(
            &mut db,
            &pool("b"),
            3,
            reserve("third", Priority::Important)
        )?
        .decision,
        Granted
    );
    assert_eq!(
        apply(&mut db, &pool("a"), 3, reserve("manual", Priority::Manual))?.decision,
        Granted
    );
    Ok(())
}
#[test]
fn reconcile_external_usage_without_double_counting() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    let mut step = |t, a| apply(&mut db, &pool("a"), t, a);
    step(1, refresh("5h", 1, 2000))?;
    assert_eq!(
        step(2, reserve("x", Priority::Normal))?.available,
        Some(7500)
    );
    let finish = || Action::Finish {
        key: "x".into(),
        actual: 300,
    };
    assert_eq!(step(3, finish())?.available, Some(7700));
    assert_eq!(step(3, finish())?.decision, Duplicate);
    assert!(step(3, reserve("x", Priority::Manual)).is_err());
    assert_eq!(step(4, refresh("5h", 4, 9000))?.available, Some(1000));
    assert!(step(5, refresh("5h", 2, 0)).is_err());
    assert_eq!(step(5, reserve("y", Priority::Normal))?.decision, Protected);
    Ok(())
}
#[test]
fn thresholds_and_stale_estimate() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    let mut step = |t, a| apply(&mut db, &pool("a"), t, a);
    step(
        1,
        Action::Configure {
            policy: Policy {
                parallel: 2,
                ..Default::default()
            },
        },
    )?;
    step(
        1,
        Action::Refresh {
            name: "5h".into(),
            window: Window {
                observed_at: 1,
                ttl: 5,
                duration: 18000,
                reset_at: 18001,
                source: Source::Estimated,
                used: 7500,
            },
        },
    )?;
    assert_eq!(
        step(1, reserve("a", Priority::Normal))?.decision,
        PriorityOnly
    );
    assert_eq!(
        step(1, reserve("b", Priority::Important))?.decision,
        Granted
    );
    assert_eq!(step(1, reserve("c", Priority::Important))?.decision, Busy);
    assert_eq!(step(6, reserve("d", Priority::Important))?.decision, Stale);
    assert!(step(4, Action::Status).is_err());
    Ok(())
}

#[test]
fn parallel_instances_share_one_balance() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    let mut step = |a| apply(&mut db, &pool("team"), 1, a);
    step(refresh("5h", 1, 3000))?;
    step(reserve("one", Priority::Normal))?;
    let mut other = reserve("again", Priority::Normal);
    if let Action::Reserve { request } = &mut other {
        request.instance.id = "one".into();
    }
    assert_eq!(step(other)?.decision, Busy);
    let status = step(reserve("two", Priority::Normal))?;
    assert_eq!(status.active, 2);
    assert_eq!(status.available, Some(6000));
    Ok(())
}

#[test]
fn compact_after_every_window_covers_charge_and_never_replay() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    let p = pool("team");
    apply(&mut db, &p, 1, refresh("weekly", 1, 1000))?;
    for t in 1..=128 {
        apply(&mut db, &p, t, refresh("5h", t, 1000))?;
        let key = t.to_string();
        assert_eq!(
            apply(&mut db, &p, t, reserve(&key, Priority::Important))?.decision,
            Granted
        );
        apply(&mut db, &p, t, Action::Finish { key, actual: 1 })?;
    }
    assert_eq!(
        apply(&mut db, &p, 129, reserve("new", Priority::Important))?.decision,
        Busy
    );
    apply(&mut db, &p, 129, refresh("weekly", 129, 1000))?;
    assert_eq!(
        apply(&mut db, &p, 130, reserve("1", Priority::Important))?.decision,
        Duplicate
    );
    assert_eq!(
        apply(&mut db, &p, 130, reserve("new", Priority::Important))?.decision,
        Granted
    );
    Ok(())
}
