use super::{Workspace, failure, files::Root};
use anyhow::{Result, ensure};
use legion_protocol::{
    ErrorCode as E, Reply,
    usage::{Account, Report, Snapshot, Source, State},
};
use legion_runtime::usage::{now, read};
use std::collections::BTreeMap;
use uuid::Uuid;

const TTL: u64 = 300;
fn age_state(s: &Snapshot, failed: bool, time: u64) -> State {
    if failed
        || time < s.observed_at
        || time - s.observed_at >= TTL
        || s.windows
            .iter()
            .any(|w| w.reset_at.is_some_and(|t| t <= time))
    {
        State::Stale
    } else {
        State::Observed
    }
}
fn metered_binding(b: &legion::Binding) -> Option<bool> {
    let (probe, _) = super::instances::spec(b).ok()?;
    Some(
        probe.adapter != "opencode"
            || probe
                .model
                .as_deref()
                .is_some_and(|m| m.starts_with("opencode-go/")),
    )
}
fn eligible(b: &legion::Binding, source: Source) -> bool {
    b.adapter == source.adapter() && metered_binding(b) == Some(true)
}
pub(super) fn record_account(
    store: &mut legion::Store,
    observed: Option<&(String, String)>,
) -> Result<Option<Uuid>> {
    match observed {
        Some((key, data)) => store.record_codex_usage(Some(key), Some(data)),
        None => store.record_codex_usage(None, None),
    }
}
impl Workspace {
    pub fn usage(&self, root: &Root, project: Uuid, refresh: Option<Source>) -> Reply {
        let run = || -> Result<Reply> {
            self.authorized_root(root, project)?;
            let _guard = if refresh.is_some() {
                Some(self.refreshing.try_lock().map_err(|_| E::ProfileBusy)?)
            } else {
                None
            };
            // Don't hold the catalog mutex while waiting for an external process or HTTPS.
            let mut failed = None;
            if let Some(source) = refresh {
                let profile = self.with_store(|store| {
                    ensure!(store.select_project(project)?, E::UnknownProject);
                    store
                        .bindings()?
                        .into_iter()
                        .find(|b| eligible(b, source))
                        .map(|b| b.profile)
                        .ok_or_else(|| E::UnsupportedRole.into())
                })?;
                if source == Source::Codex {
                    let salt = self.with_store(|s| s.identity_salt())?;
                    let observed = legion_runtime::usage::codex_account(&salt).ok();
                    self.authorized_root(root, project)?;
                    let updated = self.with_store(|s| {
                        ensure!(s.select_project(project)?, E::UnknownProject);
                        record_account(s, observed.as_ref())
                    })?;
                    if updated.is_none() {
                        failed = Some(source);
                    }
                } else {
                    let data = read(source)
                        .ok()
                        .map(|s| serde_json::to_string(&s))
                        .transpose()?;
                    if data.is_none() {
                        failed = Some(source);
                    }
                    self.authorized_root(root, project)?;
                    self.with_store(|store| {
                        ensure!(
                            store.select_project(project)?
                                && store
                                    .bindings()?
                                    .iter()
                                    .any(|b| b.profile == profile && eligible(b, source)),
                            E::PermissionDenied
                        );
                        store.record_usage(profile, data.as_deref())
                    })?;
                }
            }
            self.with_store(|store| {
                ensure!(store.select_project(project)?, E::UnknownProject);
                let mut groups = BTreeMap::new();
                for b in store.bindings()? {
                    let Some(metered) = metered_binding(&b) else {
                        continue;
                    };
                    groups
                        .entry((b.adapter, b.profile, metered))
                        .or_insert_with(Vec::new)
                        .push(b.alias);
                }
                let checked_at = now()?;
                let mut accounts = Vec::new();
                for ((adapter, profile, metered), aliases) in groups {
                    let mut state = if adapter == "cabra" {
                        State::NotMetered
                    } else {
                        State::Unknown
                    };
                    let mut age_secs = None;
                    let mut snapshot = None;
                    if metered && let Some((raw, invalid)) = store.usage_cache(profile)? {
                        let s: Snapshot = serde_json::from_str(&raw)?;
                        ensure!(s.source.adapter() == adapter, E::StorageError);
                        age_secs = checked_at.checked_sub(s.observed_at);
                        state = age_state(&s, invalid, checked_at);
                        snapshot = Some(s);
                    }
                    accounts.push(Account {
                        adapter,
                        profile,
                        aliases,
                        state,
                        age_secs,
                        snapshot,
                    });
                }
                Ok(Reply::Usage {
                    project,
                    report: Report {
                        scheduler_enabled: self.quota_roots.contains(&store.cycle_root()?),
                        checked_at,
                        project_chat_turns: store.project_turns()?,
                        accounts,
                        refresh_failed: failed,
                    },
                })
            })
        };
        run().unwrap_or_else(failure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_at_reset_expiry_failure_or_clock_skew() {
        let s = Snapshot {
            source: Source::Codex,
            observed_at: 20,
            ordinary_usage_allowed: None,
            windows: vec![],
        };
        assert!(matches!(age_state(&s, false, 319), State::Observed));
        for time in [19, 320] {
            assert!(matches!(age_state(&s, false, time), State::Stale));
        }
        assert!(matches!(age_state(&s, true, 21), State::Stale));
        let s = Snapshot {
            windows: vec![legion_protocol::usage::Window {
                group: "test".into(),
                name: "primary".into(),
                minutes: Some(300),
                used_percent: 50.,
                remaining_percent: 50.,
                reset_at: Some(21),
                blocked: None,
            }],
            ..s
        };
        assert!(matches!(age_state(&s, false, 21), State::Stale));
    }
}
