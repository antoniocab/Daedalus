use super::{Workspace, failure, files::Root};
use anyhow::{Result, ensure};
use legion_protocol::{
    ErrorCode as E, Reply,
    instances::{Entry, Operation, State},
    providers::{Probe, Runtime},
};
use uuid::Uuid;

// Do not parse configs or accept paths. The local operator explicitly names
// allowed Codex overlays. All overlays share the same account reference.
fn valid_profile(adapter: &str, name: &str) -> bool {
    adapter == "codex"
        && (1..=48).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}

pub(super) fn spec(b: &legion::Binding) -> Result<(Probe, Option<String>), E> {
    let (probe, profile): (Probe, Option<String>) =
        serde_json::from_str(&b.spec).map_err(|_| E::InvalidRequest)?;
    if probe.adapter != b.adapter
        || profile
            .as_deref()
            .is_some_and(|p| !valid_profile(&b.adapter, p))
    {
        return Err(E::InvalidRequest);
    }
    legion_runtime::adapters::validate_binding(
        &probe.adapter,
        probe.role,
        probe.model.as_deref(),
        probe.effort.as_deref(),
    )?;
    Ok((probe, profile))
}

fn configured(adapter: &str, name: &str) -> bool {
    use std::{env, path::PathBuf};
    if !valid_profile(adapter, name)
        || !env::var("LEGION_CODEX_PROFILES")
            .unwrap_or_default()
            .split(',')
            .any(|allowed| allowed == name)
    {
        return false;
    }
    let base = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".codex")));
    base.is_some_and(|p| {
        p.is_absolute()
            && p.join(format!("{name}.config.toml"))
                .symlink_metadata()
                .is_ok_and(|m| m.is_file())
    })
}

impl Workspace {
    pub fn instances(&self, root: &Root, project: Uuid, op: Operation) -> Reply {
        self.instances_with(root, project, op, legion_runtime::adapters::inspect)
    }

    fn instances_with(
        &self,
        root: &Root,
        project: Uuid,
        op: Operation,
        inspect: impl Fn(
            &legion_protocol::providers::Probe,
        ) -> Result<legion_protocol::providers::Availability, E>,
    ) -> Reply {
        let mut committed = false;
        let run = || -> Result<Reply> {
            self.authorized_root(root, project)?;
            let _slot = self.workers.worker(project)?;
            if let Operation::Register {
                target,
                config_profile,
                ..
            } = &op
            {
                if let Some(name) = config_profile {
                    ensure!(configured(&target.adapter, name), E::PermissionDenied);
                }
                inspect(target)?;
            }
            let account = if let Operation::Register {
                current_account: true,
                target,
                config_profile,
                ..
            } = &op
            {
                ensure!(
                    target.adapter == "codex" && config_profile.is_none(),
                    E::InvalidRequest
                );
                let salt = self.with_store(|s| {
                    ensure!(
                        s.select_project(project)? && self.quota_roots.contains(&s.cycle_root()?),
                        E::PermissionDenied
                    );
                    s.identity_salt()
                })?;
                let _guard = self.refreshing.try_lock().map_err(|_| E::ProfileBusy)?;
                let observed =
                    legion_runtime::usage::codex_account(&salt).map_err(|_| E::UnsupportedRole)?;
                Some(observed)
            } else {
                None
            };
            self.authorized_root(root, project)?;
            let rows = self.with_store(|store| {
                ensure!(store.select_project(project)?, E::UnknownProject);
                let mutation = !matches!(op, Operation::List);
                match op {
                    Operation::Register {
                        alias,
                        current_account: _,
                        target,
                        config_profile,
                        thread,
                    } => {
                        ensure!(
                            (1..=48).contains(&alias.len())
                                && alias
                                    .bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)),
                            E::InvalidRequest
                        );
                        if let Some(id) = thread {
                            ensure!(store.thread_info(id)?.is_some(), E::UnknownThread);
                        }
                        store.register_account_instance(
                            &alias,
                            &target.adapter,
                            &serde_json::to_string(&(&target, &config_profile))?,
                            thread,
                            account.as_ref().map(|(key, _)| key.as_str()),
                        )?;
                    }
                    Operation::List => {}
                    Operation::Reconcile { id, reservation } => {
                        store.reconcile_reservation(id, reservation)?
                    }
                    Operation::Remove { id } => store.remove_instance(id)?,
                }
                committed = mutation;
                if let Some(observed) = account.as_ref() {
                    super::usage::record_account(store, Some(observed))?;
                }
                store
                    .bindings()?
                    .into_iter()
                    .map(|b| {
                        let reservation = store.reservation(&b)?;
                        let detached = if let Some(id) = b.thread {
                            store.thread_info(id)?.is_none()
                        } else {
                            false
                        };
                        Ok((b, reservation, detached))
                    })
                    .collect::<Result<Vec<_>>>()
            })?;
            let mut entries = Vec::new();
            for (b, reserved, detached) in rows {
                // Keep reservations visible even when the adapter contract changed.
                let checked = spec(&b).and_then(|(target, config)| {
                    let available = inspect(&target)?;
                    Ok((target, config, available))
                });
                let (target, config_profile, availability, issue) = match checked {
                    Ok((target, config, available)) => {
                        (Some(target), config, Some(available), None)
                    }
                    Err(code) => (None, None, None, Some(code)),
                };
                let mut reservation = None;
                let state = match reserved {
                    Some((true, key)) => {
                        reservation = Some(key.parse()?);
                        State::Uncertain
                    }
                    Some((false, _)) => State::Reserved,
                    None if issue.is_some() => State::Incompatible,
                    None => {
                        if detached {
                            State::Detached
                        } else if availability
                            .as_ref()
                            .is_some_and(|a| a.runtime == Runtime::Missing)
                            || config_profile
                                .as_deref()
                                .is_some_and(|name| !configured(&b.adapter, name))
                        {
                            State::Unavailable
                        } else {
                            State::Idle
                        }
                    }
                };
                entries.push(Entry {
                    id: b.id,
                    alias: b.alias,
                    profile: b.profile,
                    default_profile: b.default_profile,
                    account_bound: b.account_bound,
                    config_profile,
                    thread: b.thread,
                    target,
                    availability,
                    issue,
                    state,
                    reservation,
                });
            }
            Ok(Reply::Instances { project, entries })
        };
        match run() {
            Ok(reply) => reply,
            Err(error) if committed => Reply::InstancesCommitted {
                project,
                refresh_error: error
                    .downcast_ref::<E>()
                    .copied()
                    .unwrap_or(E::StorageError),
            },
            Err(error) => failure(error),
        }
    }
}

#[test]
fn slow_probe_leaves_other_project_responsive() -> Result<()> {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir()?;
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let host = Workspace::new(dir.path().join("db"), Duration::ZERO);
    let root = Root::open(a.path(), dir.path(), &host.path)?;
    let (p, q) = host.with_store(|s| {
        Ok((
            s.register_project(&a.path().canonicalize()?)?,
            s.register_project(&b.path().canonicalize()?)?,
        ))
    })?;
    let op = serde_json::from_str(
        r#"{"action":"register","alias":"demo","target":{"adapter":"codex","role":"chat"}}"#,
    )?;
    assert!(matches!(
        host.instances(&root, p, op),
        Reply::Instances { .. }
    ));
    let (started, waiting) = mpsc::channel();
    let (done, release) = mpsc::channel();
    std::thread::scope(|scope| {
        let h = &host;
        let probe = scope.spawn(move || {
            h.instances_with(&root, p, Operation::List, |target| {
                started.send(()).unwrap();
                let _ = release.recv_timeout(Duration::from_secs(2));
                legion_runtime::adapters::inspect(target)
            })
        });
        waiting.recv_timeout(Duration::from_secs(3)).unwrap();
        let start = Instant::now();
        let result = host.handle(legion_protocol::Command::GoalCreate {
            thread: None,
            project: q,
            key: "b".into(),
            objective: "B".into(),
        });
        let elapsed = start.elapsed();
        let _ = done.send(());
        eprintln!("Project B during provider inspection: {elapsed:?}");
        assert!(matches!(probe.join().unwrap(), Reply::Instances { .. }));
        assert!(!matches!(result, Reply::Error { .. }));
        assert!(elapsed < Duration::from_secs(1));
    });
    Ok(())
}

#[test]
fn refresh_failure_does_not_report_committed_changes_as_rejected() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let project_dir = tempfile::tempdir()?;
    let host = Workspace::new(dir.path().join("db"), std::time::Duration::ZERO);
    let root = Root::open(project_dir.path(), dir.path(), &host.path)?;
    let p = host.with_store(|store| store.register_project(&project_dir.path().canonicalize()?))?;
    let register = |alias: &str| -> Result<Operation> {
        Ok(serde_json::from_value(
            serde_json::json!({"action":"register","alias":alias,"target":{"adapter":"cabra","role":"chat"}}),
        )?)
    };
    assert!(matches!(
        host.instances(&root, p, register("old")?),
        Reply::Instances { .. }
    ));
    // Simulate unreadable reservation data only consulted when refreshing the list.
    let key = host.with_store(|s| Ok(serde_json::to_string(&s.bindings()?[0].pool())?))?;
    let db = rusqlite::Connection::open(&host.path)?;
    db.execute("INSERT INTO quota_pools VALUES(?,?)", [&key, "invalid"])?;
    assert!(matches!(
        host.instances(&root, p, Operation::List),
        Reply::Error {
            code: E::StorageError
        }
    ));
    assert!(
        matches!(host.instances(&root,p,register("new")?),Reply::InstancesCommitted{project,refresh_error:E::StorageError} if project==p)
    );
    assert!(matches!(
        host.instances(&root, p, register("bad name")?),
        Reply::Error {
            code: E::InvalidRequest
        }
    ));
    db.execute("DELETE FROM quota_pools WHERE id=?", [&key])?;
    let Reply::Instances { entries, .. } = host.instances(&root, p, Operation::List) else {
        anyhow::bail!("list")
    };
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].alias, "new");
    Ok(())
}
