use anyhow::{Result, bail};
use legion::{
    State, Store,
    cycle::{self, Checked, Draft, Edit, Engine, Verdict},
};
use std::cell::Cell;

#[test]
fn approval_is_exclusive_scoped_and_persistent() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let db = a.path().join("x.db");
    let mut store = Store::open(&db, a.path())?;
    let (goal, _) = store.run_cycle("task", "k", |_| Ok(("patch".into(), vec![])))?;
    let id = goal.id;
    let mut other = Store::open(&db, b.path())?;
    assert!(other.cycle_review(id).is_err());
    assert!(
        other
            .decide_cycle(id, true, |_| panic!("wrong project"))
            .is_err()
    );
    assert!(store.decide_cycle(id, true, |_| bail!("stale")).is_err());
    assert_eq!(store.cycle_review(id)?.0, State::Review);
    store.decide_cycle(id, false, |_| panic!("rejection executed the patch"))?;
    drop(store);
    let mut store = Store::open(&db, a.path())?;
    assert_eq!(store.cycle_review(id)?.0, State::Rejected);
    assert!(
        store
            .decide_cycle(id, true, |_| panic!("applied twice"))
            .is_err()
    );
    let (again, started) = store.run_cycle("task", "k", |_| panic!("called twice"))?;
    assert!(!started);
    assert_eq!(again.state, State::Rejected);
    let (pilot, _) = store.run_pilot("test", None, || Ok(("data".into(), vec![])))?;
    assert!(
        store
            .decide_cycle(pilot.id, true, |_| panic!("pilot is not a cycle"))
            .is_err()
    );
    Ok(())
}

#[test]
fn concurrent_approval_executes_at_most_once() -> Result<()> {
    let a = tempfile::tempdir()?;
    let db = a.path().join("x.db");
    let mut first = Store::open(&db, a.path())?;
    let second = Store::open(&db, a.path())?;
    let (goal, _) = first.run_cycle("test", "key", |_| Ok(("data".into(), vec![])))?;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let count = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let handles = [first, second].map(|mut store| {
            let count = &count;
            s.spawn(move || {
                store.decide_cycle(goal.id, true, |data| {
                    assert_eq!(data, "data");
                    count.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
            })
        });
        let successes = handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .filter(Result::is_ok)
            .count();
        assert_eq!(successes, 1);
    });
    assert_eq!(count.load(Ordering::SeqCst), 1);
    Ok(())
}

struct Failing {
    calls: Cell<u8>,
}
impl Engine for Failing {
    fn propose(&mut self, feedback: &str) -> Result<Draft> {
        if self.calls.get() > 0 {
            assert!(feedback.contains("error E123"));
        }
        self.calls.set(self.calls.get() + 1);
        Ok(Draft {
            plan: "plan".into(),
            edits: vec![],
        })
    }
    fn check(&mut self, _: &[Edit]) -> Result<Checked> {
        bail!("error E123")
    }
    fn review(&mut self, _: &Draft, _: &Checked) -> Result<Verdict> {
        panic!("review before checks")
    }
}
#[test]
fn failure_stops_at_budget_and_never_asks_to_apply() -> Result<()> {
    let a = tempfile::tempdir()?;
    let mut store = Store::open(&a.path().join("test.db"), a.path())?;
    let mut fake = Failing {
        calls: Cell::new(0),
    };
    assert!(cycle::run(&mut fake, 5, &|_| Ok(())).is_err());
    assert!(
        store
            .run_cycle("fail", "f", |log| {
                cycle::run(&mut fake, 2, log)?;
                panic!("failure reached review")
            })
            .is_err()
    );
    assert_eq!(fake.calls.get(), 2);
    let goal = &store.list()?[0];
    assert_eq!(goal.state, State::Failed);
    assert!(store.cycle_review(goal.id).is_err());
    assert!(
        store
            .history(goal.id)?
            .iter()
            .any(|e| e.detail.contains("error E123"))
    );
    Ok(())
}

#[test]
fn retry_only_actionable_model_payloads() {
    use cycle::Failure::*;
    struct Fault(cycle::Failure, usize);
    impl Engine for Fault {
        fn propose(&mut self, feedback: &str) -> Result<Draft> {
            if self.1 > 0 {
                assert!(feedback.contains(if self.0 == InvalidPlan {
                    "worker y task"
                } else {
                    "file, before y after"
                }));
            }
            self.1 += 1;
            Err(self.0.into())
        }
        fn check(&mut self, _: &[Edit]) -> Result<Checked> {
            panic!("no edits")
        }
        fn review(&mut self, _: &Draft, _: &Checked) -> Result<Verdict> {
            panic!("no patch")
        }
    }
    for kind in [
        InvalidPlan,
        InvalidEdits,
        InvalidReview,
        Context,
        Timeout,
        Quota,
        Truncated,
        InvalidEnvelope,
    ] {
        let mut engine = Fault(kind, 0);
        let err = cycle::run(&mut engine, 3, &|_| Ok(())).err().unwrap();
        assert_eq!(err.downcast_ref::<cycle::Failure>(), Some(&kind));
        assert_eq!(
            engine.1,
            if matches!(kind, InvalidPlan | InvalidEdits) {
                3
            } else {
                1
            }
        );
    }
}
