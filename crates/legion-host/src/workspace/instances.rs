use super::{Workspace, failure, files::Root};
use anyhow::{Result, ensure};
use legion_protocol::{
    ErrorCode as E, Reply,
    instances::{Entry, Operation, State},
    providers::Runtime,
};
use uuid::Uuid;

// Do not parse configs or accept paths. The local operator explicitly names
// allowed Codex overlays. All overlays share the same account reference.
fn configured(adapter: &str, name: &str) -> bool {
    use std::{env, path::PathBuf};
    if adapter != "codex"
        || !(1..=48).contains(&name.len())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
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
        let run = || -> Result<Reply> {
            self.authorized_root(root, project)?;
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
                self.authorized_root(root, project)?;
                Some(observed)
            } else {
                None
            };
            self.with_store(|store| {
                ensure!(store.select_project(project)?, E::UnknownProject);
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
                        if let Some(name) = &config_profile {
                            ensure!(configured(&target.adapter, name), E::PermissionDenied);
                        }
                        legion_runtime::adapters::inspect(&target)?;
                        store.register_account_instance(
                            &alias,
                            &target.adapter,
                            &serde_json::to_string(&(&target, &config_profile))?,
                            thread,
                            account.as_ref().map(|(key, _)| key.as_str()),
                        )?;
                        if let Some(observed) = account.as_ref() {
                            super::usage::record_account(store, Some(observed))?;
                        }
                    }
                    Operation::List => {}
                    Operation::Reconcile { id, reservation } => {
                        store.reconcile_reservation(id, reservation)?
                    }
                    Operation::Remove { id } => store.remove_instance(id)?,
                }
                let mut entries = Vec::new();
                for b in store.bindings()? {
                    let (target, config_profile): (_, Option<String>) =
                        serde_json::from_str(&b.spec)?;
                    let availability = legion_runtime::adapters::inspect(&target)?;
                    let mut reservation = None;
                    let state = match store.reservation(&b)? {
                        Some((true, key)) => {
                            reservation = Some(key.parse()?);
                            State::Uncertain
                        }
                        Some((false, _)) => State::Reserved,
                        None => {
                            if let Some(id) = b.thread
                                && store.thread_info(id)?.is_none()
                            {
                                State::Detached
                            } else if availability.runtime == Runtime::Missing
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
                        state,
                        reservation,
                    });
                }
                Ok(Reply::Instances { project, entries })
            })
        };
        run().unwrap_or_else(failure)
    }
}
