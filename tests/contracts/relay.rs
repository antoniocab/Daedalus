use anyhow::{Result, bail};
use legion::{Edge, Mode, Role, State, Store, Team};
use legion_protocol::providers::{BUILTIN, Catalog, Tools};
use legion_runtime::relay::{Adapter, Packet, Registry, Request, Step};
use std::cell::Cell;
use uuid::Uuid;

fn mode(leader: &str, workers: &[&str], role: Role) -> Mode {
    Mode::Team {
        team: Team {
            coordinator: leader.into(),
            workers: workers.iter().map(|w| w.to_string()).collect(),
            role,
            default_worker: None,
        },
    }
}
fn fixture() -> Result<(tempfile::TempDir, Store, i64)> {
    let dir = tempfile::tempdir()?;
    let mut store = Store::open(&dir.path().join("db"), dir.path())?;
    let (g, _) = store.run_pilot("private objective", Some("initial"), || {
        Ok((
            "private patch".into(),
            vec![
                Edge::new("root", "delegada_a", "old"),
                Edge::new("patch", "verificado_por", "2/2"),
                Edge::new("patch", "private", "secret"),
            ],
        ))
    })?;
    store.set_mode(&mode(
        "goat",
        &["alias", "a", "b", "c"],
        Role::CoordinateOnly,
    ))?;
    Ok((dir, store, g.id))
}
fn simulated() -> Catalog {
    let mut cat = BUILTIN.clone();
    let mut tool = cat.profiles["cabra"].clone();
    tool.tools = Tools::Legion;
    tool.assign = true;
    tool.propose_edits = true;
    tool.review = true;
    for id in ["goat", "a", "b", "c"] {
        cat.profiles.insert(id.into(), tool.clone());
    }
    cat
}
fn registry(cat: &Catalog) -> Registry<'_> {
    Registry {
        catalog: cat,
        aliases: [("alias".to_owned(), "goat".to_owned())].into(),
    }
}
fn request(to: &str, step: Step) -> Request<'_> {
    Request {
        key: Uuid::new_v4(),
        destination: to,
        step,
        participation: None,
        summary: "approved",
        evidence: None,
    }
}
struct New<'a>(&'a str, &'a Cell<usize>, bool);
impl Adapter for New<'_> {
    fn id(&self) -> &str {
        self.0
    }
    fn receive(&self, p: &Packet) -> Result<String> {
        self.1.set(self.1.get() + 1);
        assert_eq!(p.summary, "approved");
        if self.2 {
            bail!("lost connection")
        }
        Ok("private response".into())
    }
}

#[test]
fn explicit_preview_scopes_evidence_and_never_grants_new_permissions() -> Result<()> {
    let (_dir, mut store, id) = fixture()?;
    let cat = simulated();
    let r = registry(&cat);
    let calls = Cell::new(0);
    let before = store.history(id)?.len();
    let edge = Edge::new("patch", "verificado_por", "2/2");
    let mut q = request("goat", Step::Coordinate);
    q.evidence = Some(&edge);
    let preview = r.preview(&mut store, id, q)?;
    assert_eq!(preview.destination(), "goat");
    assert_eq!(
        serde_json::to_value(preview.packet())?,
        serde_json::json!({"summary":"approved","step":"coordinate","evidence":"2/2","previous":null})
    );
    drop(preview);
    assert!(
        r.preview(&mut store, id, request("goat", Step::Coordinate))?
            .approve(&New("a", &calls, false))
            .is_err()
    );
    let forged = Edge::new("patch", "verificado_por", "forged");
    let mut q = request("goat", Step::Coordinate);
    q.evidence = Some(&forged);
    assert!(r.preview(&mut store, id, q).is_err());
    assert_eq!(store.history(id)?.len(), before);
    assert_eq!(calls.get(), 0);
    Ok(())
}

#[test]
fn exclusive_alias_and_one_task_override_do_not_leak_into_the_next_assignment() -> Result<()> {
    let (_dir, mut store, id) = fixture()?;
    let cat = simulated();
    let r = registry(&cat);
    let calls = Cell::new(0);
    assert!(
        r.preview(&mut store, id, request(" ALIAS ", Step::Implement))
            .is_err()
    );
    store.set_mode(&mode("goat", &[], Role::CoordinateOnly))?;
    assert!(
        r.preview(&mut store, id, request("goat", Step::Implement))
            .is_err()
    );
    let mut q = request("goat", Step::Implement);
    q.participation = Some(Role::Participate);
    r.preview(&mut store, id, q)?
        .approve(&New("goat", &calls, false))?;
    assert!(
        r.preview(&mut store, id, request("goat", Step::Test))
            .is_err()
    );
    assert!(
        r.preview(&mut store, id, request("goat", Step::Review))?
            .approve(&New("goat", &calls, false))?
            .self_review
    );
    assert_eq!(store.mode()?, Some(mode("goat", &[], Role::CoordinateOnly)));
    Ok(())
}

#[test]
fn bidirectional_chain_reselects_allowed_peers_and_deduplicates_after_restart() -> Result<()> {
    let (dir, mut store, id) = fixture()?;
    let cat = simulated();
    let r = registry(&cat);
    let calls = Cell::new(0);
    let key = Uuid::new_v4();
    let mut first = request("a", Step::Test);
    first.key = key;
    r.preview(&mut store, id, first)?
        .approve(&New("a", &calls, false))?;
    let mut store = Store::open(&dir.path().join("db"), dir.path())?;
    let mut replay = request("b", Step::Implement);
    replay.key = key;
    assert!(r.preview(&mut store, id, replay).is_err());
    assert!(r.preview(&mut store, id, request("b", Step::Test)).is_err());
    for (from, to, step) in [
        ("a", "b", Step::Implement),
        ("b", "c", Step::Verify),
        ("c", "a", Step::Review),
    ] {
        let out = r
            .preview(&mut store, id, request(to, step))?
            .approve(&New(to, &calls, false))?;
        assert_eq!((out.from.as_str(), out.to.as_str()), (from, to));
        assert!(!out.self_review);
    }
    store.set_mode(&mode("b", &["a"], Role::CoordinateOnly))?;
    assert!(
        r.preview(&mut store, id, request("c", Step::Explain))
            .is_err()
    );
    assert!(
        r.preview(&mut store, id, request("goat", Step::Coordinate))
            .is_err()
    );
    r.preview(&mut store, id, request("b", Step::Coordinate))?
        .approve(&New("b", &calls, false))?;
    assert_eq!(calls.get(), 5);
    assert_eq!(store.list()?.len(), 1);
    assert_eq!(store.list()?[0].state, State::Review);
    assert_eq!(store.pilot_review(id)?, "private patch");
    for e in store
        .history(id)?
        .iter()
        .filter(|e| e.detail.starts_with("relay-v1 "))
    {
        assert!(!e.detail.contains("private") && !e.detail.contains("approved"));
    }
    Ok(())
}

#[test]
fn lost_response_freezes_the_chain_even_after_restart() -> Result<()> {
    let (dir, mut store, id) = fixture()?;
    let cat = simulated();
    let r = registry(&cat);
    let calls = Cell::new(0);
    assert!(
        r.preview(&mut store, id, request("a", Step::Implement))?
            .approve(&New("a", &calls, true))
            .is_err()
    );
    drop(store);
    let mut store = Store::open(&dir.path().join("db"), dir.path())?;
    assert!(
        r.preview(&mut store, id, request("b", Step::Verify))
            .is_err()
    );
    assert_eq!(calls.get(), 1);
    assert_eq!(store.pilot_review(id)?, "private patch");
    Ok(())
}

#[test]
fn competing_previews_only_allow_one_dispatch_and_reject_stale_teams() -> Result<()> {
    let (dir, mut store, id) = fixture()?;
    let mut client = Store::open(&dir.path().join("db"), dir.path())?;
    let cat = simulated();
    let r = registry(&cat);
    let calls = Cell::new(0);
    let a = r.preview(&mut store, id, request("a", Step::Test))?;
    let b = r.preview(&mut client, id, request("b", Step::Implement))?;
    a.approve(&New("a", &calls, false))?;
    assert!(b.approve(&New("b", &calls, false)).is_err());
    let b = r.preview(&mut client, id, request("b", Step::Implement))?;
    store.set_mode(&mode("goat", &[], Role::Participate))?;
    assert!(b.approve(&New("b", &calls, false)).is_err());
    assert_eq!(calls.get(), 1);
    Ok(())
}

#[test]
fn partial_team_participation_requires_both_permission_and_verified_capability() -> Result<()> {
    let (_dir, mut store, id) = fixture()?;
    let calls = Cell::new(0);
    store.set_mode(&mode("opencode", &["claude"], Role::CoordinateOnly))?;
    let base = registry(&BUILTIN);
    assert!(
        base.preview(&mut store, id, request("codex", Step::Implement))
            .is_err()
    );
    assert!(
        base.preview(&mut store, id, request("opencode", Step::Test))
            .is_err()
    );
    store.set_mode(&mode("opencode", &["claude"], Role::Participate))?;
    let mut restricted = BUILTIN.clone();
    restricted
        .profiles
        .get_mut("opencode")
        .unwrap()
        .propose_edits = false;
    assert!(
        registry(&restricted)
            .preview(&mut store, id, request("opencode", Step::Test))
            .is_err()
    );
    let r = base;
    for (to, step) in [
        ("opencode", Step::Test),
        ("claude", Step::Implement),
        ("opencode", Step::Verify),
    ] {
        r.preview(&mut store, id, request(to, step))?
            .approve(&New(to, &calls, false))?;
    }
    assert_eq!(calls.get(), 3);
    assert!(BUILTIN.profiles["opencode"].propose_edits);
    Ok(())
}

#[test]
fn production_review_requires_consent_membership_and_single_attempt() {
    use legion_protocol::ErrorCode as E;
    use legion_runtime::relay::review_route;
    let team = mode("opencode", &["codex", "claude"], Role::CoordinateOnly);
    let target = Some("claude/sonnet");
    for (worker, destination, share, attempts, error) in [
        ("codex", target, false, 1, E::PermissionDenied),
        ("codex", None, true, 1, E::InvalidRequest),
        ("codex", target, true, 2, E::InvalidRequest),
        ("claude", target, true, 1, E::UnsupportedRole),
        ("codex", Some("deepseek/foo"), true, 1, E::UnsupportedRole),
        (
            "codex",
            Some("claude/--invalid"),
            true,
            1,
            E::InvalidRequest,
        ),
    ] {
        assert_eq!(
            review_route(&team, worker, destination, share, attempts).err(),
            Some(error)
        );
    }
    assert_eq!(
        review_route(
            &mode("opencode", &["codex"], Role::Participate),
            "codex",
            target,
            true,
            1
        )
        .err(),
        Some(E::PermissionDenied)
    );
    assert!(
        review_route(&team, "codex", None, false, 3)
            .unwrap()
            .is_none()
    );
}

#[test]
fn team_cycles_are_capability_based_and_participation_is_scoped() {
    use legion_protocol::{
        ErrorCode as E,
        providers::{BUILTIN, Role as Capability},
    };
    use legion_runtime::{check_cycle_roles, routing::task_mode};
    let peers = ["codex", "opencode", "claude", "api"];
    for leader in peers {
        for worker in peers {
            let saved = mode(leader, &[worker], Role::CoordinateOnly);
            assert!(BUILTIN.require(worker, Capability::Reviewer).is_ok());
            if worker == leader {
                let once = task_mode(saved.clone(), true, Some(leader)).unwrap();
                assert_eq!(
                    check_cycle_roles(&once, true, Some(worker)).unwrap(),
                    worker
                );
                assert_eq!(
                    check_cycle_roles(&saved, true, Some(worker)),
                    Err(E::PermissionDenied)
                );
            } else {
                assert_eq!(check_cycle_roles(&saved, true, None).unwrap(), worker);
                assert!(task_mode(saved, true, Some(worker)).is_err());
            }
        }
    }
}
