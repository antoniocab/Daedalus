//! The caller commits only after the state, event and related evidence succeed.
use super::State;
use anyhow::Context;
use rusqlite::params;

pub(super) fn record(
    tx: &rusqlite::Transaction<'_>,
    project: &str,
    id: i64,
    state: State,
    detail: &str,
) -> anyhow::Result<()> {
    let inserted = tx
        .execute(
            "INSERT INTO events (goal, state, detail)
             SELECT id, state, ?1
             FROM goals
             WHERE project = ?2 AND id = ?3 AND state = ?4",
            params![detail, project, id, state.name()],
        )
        .context("No se pudo registrar el evento")?;

    if inserted != 1 {
        anyhow::bail!(
            "No se pudo registrar el evento: el objetivo no existe o no está en el estado esperado"
        );
    }

    Ok(())
}

pub(super) fn transition(
    tx: &rusqlite::Transaction<'_>,
    project: &str,
    id: i64,
    from: State,
    to: State,
    detail: &str,
) -> anyhow::Result<()> {
    if from == to {
        anyhow::bail!("El estado de destino coincide con el actual");
    }

    let updated = tx
        .execute(
            "UPDATE goals
             SET state = ?1
             WHERE project = ?2 AND id = ?3 AND state = ?4",
            params![to.name(), project, id, from.name()],
        )
        .context("No se pudo cambiar el estado")?;

    if updated != 1 {
        anyhow::bail!("Objetivo ajeno, inexistente o con estado inesperado");
    }

    record(tx, project, id, to, detail)
}

#[cfg(test)]
mod tests {
    use super::super::{Store, Transition};
    use super::{State, record, transition};
    use anyhow::Result;

    fn states(store: &Store, id: i64) -> Result<Vec<String>> {
        Ok(store.history(id)?.into_iter().map(|e| e.state).collect())
    }

    #[test]
    fn missing_events_roll_back_creation_and_pause() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(&dir.path().join("legion.db"), dir.path())?;
        store.db.execute_batch(
            "CREATE TEMP TRIGGER skip BEFORE INSERT ON events
             BEGIN SELECT RAISE(IGNORE); END;",
        )?;
        assert!(store.add("task", Some("key")).is_err());
        assert!(store.list()?.is_empty());
        store.db.execute_batch("DROP TRIGGER skip")?;
        let id = store.add("task", Some("key"))?.id;
        assert_eq!(store.add("task", Some("key"))?.id, id);

        store.db.execute_batch(
            "CREATE TEMP TRIGGER fault BEFORE INSERT ON events
             BEGIN SELECT RAISE(ABORT, 'fault'); END;",
        )?;
        assert!(store.change(id, Transition::Pause).is_err());
        assert_eq!(store.list()?[0].state, State::Queued);
        assert_eq!(states(&store, id)?, ["queued"]);
        store.db.execute_batch("DROP TRIGGER fault")?;
        store.change(id, Transition::Pause)?;
        assert!(store.change(id, Transition::Pause).is_err());
        assert_eq!(store.list()?[0].state, State::Paused);
        assert_eq!(states(&store, id)?, ["queued", "paused"]);
        Ok(())
    }

    #[test]
    fn stale_or_foreign_writes_leave_no_trace() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(&dir.path().join("legion.db"), dir.path())?;
        let id = store.add("task", None)?.id;
        let tx = store.db.transaction()?;
        for (project, from) in [
            (store.project.as_str(), State::Paused),
            ("other", State::Queued),
        ] {
            assert!(record(&tx, project, id, from, "stale").is_err());
            assert!(transition(&tx, project, id, from, State::Cancelled, "stale").is_err());
        }
        tx.commit()?;
        assert_eq!(store.list()?[0].state, State::Queued);
        assert_eq!(states(&store, id)?, ["queued"]);
        Ok(())
    }

    #[test]
    fn failed_final_event_preserves_claim_but_rolls_back_evidence() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("legion.db");
        let mut store = Store::open(&path, dir.path())?;
        store.db.execute_batch(
            "CREATE TEMP TRIGGER fault BEFORE INSERT ON events WHEN NEW.state='review'
             BEGIN SELECT RAISE(IGNORE); END;",
        )?;
        let result = store.run_cycle("task", "key", |progress| {
            progress("step")?;
            Ok(("patch".into(), vec![crate::Edge::new("a", "b", "c")]))
        });
        assert!(result.is_err());
        drop(store);
        let mut store = Store::open(&path, dir.path())?;
        let (goal, started) = store.run_cycle("task", "key", |_| panic!("duplicate"))?;
        assert!(!started);
        assert_eq!(goal.state, State::Running);
        assert_eq!(states(&store, goal.id)?, ["running", "running"]);
        assert!(store.memory(goal.id, "a", 1)?.is_empty());
        Ok(())
    }

    #[test]
    fn failed_decision_event_keeps_proposal_in_review() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(&dir.path().join("legion.db"), dir.path())?;
        let (goal, _) = store.run_cycle("task", "key", |_| Ok(("patch".into(), vec![])))?;
        store.db.execute_batch(
            "CREATE TEMP TRIGGER fault BEFORE INSERT ON events
             BEGIN SELECT RAISE(IGNORE); END;",
        )?;
        for approve in [false, true] {
            assert!(
                store
                    .decide_cycle(goal.id, approve, |_| panic!("premature patch"))
                    .is_err()
            );
            assert_eq!(store.cycle_review(goal.id)?.0, State::Review);
            assert_eq!(states(&store, goal.id)?, ["running", "review"]);
        }
        Ok(())
    }
}
