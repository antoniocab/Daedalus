use anyhow::Result;
use legion::{Edge, Store};

#[test]
fn paths_are_bidirectional_bounded_and_do_not_mix_projects() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let db = a.path().join("memory.db");
    let mut store = Store::open(&db, a.path())?;
    let mut other = Store::open(&db, b.path())?;
    let id = store.remember("Daedalus", "usa", "Legion")?;
    assert_eq!(id, store.remember(" Daedalus ", "usa", "Legion")?);
    store.remember("Legion", "persiste", "SQLite")?;
    store.remember("SQLite", "razón", "portabilidad")?;
    other.remember("SQLite", "razón", "secreto")?;
    assert!(other.forget(id).is_err());
    drop(store);
    let mut store = Store::open(&db, a.path())?;
    for hops in 0..=2 {
        let hits = store.recall("portabilidad", hops, 12, 2048)?;
        assert_eq!(hits.len(), usize::from(hops) + 1);
        assert!(
            hits.iter()
                .all(|x| x.state == "usuario" && x.target != "secreto")
        );
    }
    store.remember("portabilidad", "beneficia", "Daedalus")?;
    assert_eq!(store.recall("RAZON", 2, 12, 2048)?.len(), 4);
    store.forget(id)?;
    assert_eq!(store.recall("Daedalus", 0, 12, 2048)?.len(), 1);
    assert!(store.forget(id).is_err());
    assert_eq!(other.recall("SQLite", 2, 12, 2048)?.len(), 1);
    Ok(())
}

#[test]
fn context_is_valid_json_even_at_the_exact_utf8_limit() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut store = Store::open(&root.path().join("memory.db"), root.path())?;
    store.remember("Reloj", "decisión", "Duración · \"65\" 🐐")?;
    let item = store.recall("reloj", 0, 1, 2048)?;
    let len = serde_json::to_vec(&item)?.len();
    assert_eq!(store.recall("reloj", 0, 1, len)?.len(), 1);
    assert!(store.recall("reloj", 0, 1, len - 1)?.is_empty());
    assert!(store.recall("reloj", 3, 1, 512).is_err());
    assert!(store.recall("**", 0, 1, 512).is_err());
    assert_eq!(store.recall("\"reloj\" OR (NOT*)", 0, 1, 512)?.len(), 1);
    for n in 0..80 {
        store.remember("Reloj", "medida", &format!("índice {n}"))?;
    }
    for bytes in [2, 128, 512, 2048] {
        let hits = store.recall("reloj", 2, 12, bytes)?;
        assert!(hits.len() <= 12 && serde_json::to_vec(&hits)?.len() <= bytes);
    }
    Ok(())
}

#[test]
fn run_evidence_preserves_scope_state_and_history() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = root.path().join("memory.db");
    let mut s = Store::open(&db, root.path())?;
    let (a, _) = s.run_cycle("one", "1", |_| {
        Ok((
            "x".into(),
            vec![
                Edge::new("Ciclo", "archivo", "reloj.rs"),
                Edge::new("Ciclo", "prueba", "uno"),
            ],
        ))
    })?;
    let (b, _) = s.run_cycle("two", "2", |_| {
        Ok(("y".into(), vec![Edge::new("Ciclo", "archivo", "otro.rs")]))
    })?;
    let hits = s.recall("reloj", 2, 12, 2048)?;
    assert_eq!(hits.len(), 2);
    assert!(
        hits.iter()
            .all(|h| h.goal == Some(a.id) && h.state == "review")
    );
    s.decide_cycle(b.id, false, |_| unreachable!())?;
    assert!(s.recall("otro", 0, 12, 2048)?.is_empty());
    s.decide_cycle(a.id, true, |_| Ok(()))?;
    let hits = s.recall("reloj", 0, 12, 2048)?;
    assert_eq!(hits[0].state, "applied");
    s.forget(hits[0].id)?;
    drop(s);
    let s = Store::open(&db, root.path())?;
    assert!(s.recall("reloj", 2, 12, 2048)?.is_empty());
    assert_eq!(s.memory(a.id, "Ciclo", 1)?.len(), 2);
    Ok(())
}

#[test]
fn failed_cycle_indexes_only_the_clippy_rule_and_file() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = root.path().join("graph.db");
    let mut store = Store::open(&db, root.path())?;
    let diagnostic = "Validación fallida · Componente rust:.: cargo clippy --offline\nerror: sample\n --> src/calculo.rs:5:35\n  | texto privado\n = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#identity_op";
    assert!(
        store
            .run_cycle("test", "lint", |log| {
                log(diagnostic)?;
                log(&diagnostic.replace("src/calculo.rs", "/private/otro.rs"))?;
                anyhow::bail!("fin")
            })
            .is_err()
    );
    let rows = store.recall("clippy", 2, 12, 2048)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, "failed");
    assert_eq!(rows[0].source, "src/calculo.rs");
    assert_eq!(rows[0].target, "clippy::identity_op");
    store.forget(rows[0].id)?;
    drop(store);
    assert!(
        Store::open(&db, root.path())?
            .recall("clippy", 0, 12, 2048)?
            .is_empty()
    );
    Ok(())
}

#[test]
fn ranking_is_stable_when_another_project_changes_term_frequency() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let db = a.path().join("memory.db");
    let mut store = Store::open(&db, a.path())?;
    let mut other = Store::open(&db, b.path())?;
    let alpha = store.remember("alpha", "dep", "x")?;
    let beta = store.remember("beta", "dep", "y")?;
    let ids = |limit| -> Result<Vec<i64>> {
        Ok(store
            .recall("alpha beta", 0, limit, 2048)?
            .into_iter()
            .map(|f| f.id)
            .collect())
    };
    assert_eq!(ids(2)?, [beta, alpha]);
    for n in 0..6 {
        other.remember("beta", "dep", &n.to_string())?;
    }
    assert_eq!(ids(1)?, [beta]);
    assert_eq!(ids(2)?, [beta, alpha]);
    store.forget(beta)?;
    assert_eq!(ids(2)?, [alpha]);
    Ok(())
}
