//! An operator pins a project at host startup. Only managed /goal dispatches
//! may wait for a provider and resume without a second run ticket.
use super::*;
use anyhow::Context;
use legion::{
    Binding, Wait,
    cycle::Admission,
    quota::{Decision, Instance, Policy, Priority, Request, Window},
};
use legion_protocol::usage::{Snapshot, Source};
use legion_runtime::usage::{now, read};

pub(super) use legion::CycleCharge as Charge;
enum Outcome {
    Paused,
    Allow(Charge),
    Wait(u64, &'static str),
    Hold(&'static str),
}
fn source(adapter: &str, model: &str) -> Result<Source> {
    match adapter {
        "codex" => Ok(Source::Codex),
        "claude" => Ok(Source::Claude),
        "opencode" if model.starts_with("opencode-go/") => Ok(Source::Opencode),
        _ => anyhow::bail!(ErrorCode::UnsupportedRole),
    }
}
fn binding(store: &Store, a: &Admission, job: &Job) -> Result<Binding> {
    resolve_binding(store, &a.adapter, &a.model, job)
}
fn resolve_binding(store: &Store, adapter: &str, model: &str, job: &Job) -> Result<Binding> {
    let src = source(adapter, model)?;
    for b in store.bindings()? {
        if src == Source::Codex
            && !job
                .codex_profile
                .map_or(b.default_profile, |id| b.profile == id)
        {
            continue;
        }
        if b.adapter != adapter {
            continue;
        }
        let Ok((probe, config)) = super::super::instances::spec(&b) else {
            continue;
        };
        if config.is_none()
            && probe.model.as_deref().is_none_or(|m| m == model)
            && (src != Source::Opencode || probe.model.is_some())
        {
            return Ok(b);
        }
    }
    anyhow::bail!(ErrorCode::ProviderUnavailable)
}

// Check only the slots offered to this plan. No probes, reservations or model
// calls here. Admission still verifies the active identity at dispatch time.
pub(super) fn preflight(store: &Store, job: &Job, mode: &Mode) -> Result<()> {
    if job.quota.is_none() {
        return Ok(());
    }
    let Mode::Team { team } = mode else {
        anyhow::bail!(ErrorCode::UnsupportedRole)
    };
    let brain = job
        .coordinator_model
        .as_deref()
        .ok_or(ErrorCode::InvalidRequest)?;
    let worker = legion_runtime::check_cycle_roles(mode, true, job.worker.as_deref())?;
    resolve_binding(
        store,
        &team.coordinator.trim().to_ascii_lowercase(),
        brain,
        job,
    )?;
    resolve_binding(
        store,
        &worker,
        job.worker_model
            .as_deref()
            .ok_or(ErrorCode::InvalidRequest)?,
        job,
    )?;
    if let Some(s) = &job.selection {
        resolve_binding(store, &s.review_adapter, &s.review_model, job)?;
    }
    for slot in &job.agents {
        let (adapter, model) = slot.split_once('/').ok_or(ErrorCode::InvalidRequest)?;
        resolve_binding(store, adapter, model, job)?;
    }
    Ok(())
}
fn night_wait(t: u64) -> Option<u64> {
    let day = t % 86400;
    (6 * 3600..22 * 3600)
        .contains(&day)
        .then(|| t - day + 22 * 3600)
}
fn limiting(s: &Snapshot, t: u64) -> Option<Window> {
    if s.observed_at > t || t - s.observed_at >= 300 || s.windows.is_empty() {
        return None;
    }
    if s.source == Source::Codex && s.ordinary_usage_allowed != Some(true) {
        return None;
    }
    let mut used = 0;
    let mut reset = u64::MAX;
    for w in &s.windows {
        let at = w.reset_at?;
        if at <= t || !(0.0..=100.0).contains(&w.used_percent) {
            return None;
        }
        reset = reset.min(at);
        used = used.max(if w.blocked == Some(true) {
            10000
        } else {
            (w.used_percent * 100.).ceil() as u16
        });
    }
    // A conservative projection of the strictest current window. On expiry
    // fetch the entire set again, never assume a weekly or monthly refill.
    Some(Window {
        duration: u64::MAX,
        reset_at: reset,
        observed_at: s.observed_at,
        ttl: 300,
        used,
        source: legion::quota::Source::Observed,
    })
}
fn snapshot(store: &Store, b: &Binding, t: u64) -> Result<Option<Window>> {
    if let Some((raw, false)) = store.usage_cache(b.profile)? {
        let s: Snapshot = serde_json::from_str(&raw)?;
        if s.source.adapter() == b.adapter {
            return Ok(limiting(&s, t));
        }
    }
    Ok(None)
}
fn check(
    store: &mut Store,
    id: i64,
    job: &Job,
    a: &Admission,
    b: &Binding,
    dispatch: Option<&legion::cycle::Barrier>,
) -> Result<Outcome> {
    let preview = dispatch.is_none();
    let t = now()?;
    if store.quota_calls(id)? >= job.call_budget.unwrap_or(6) {
        return Ok(Outcome::Hold("presupuesto de llamadas agotado"));
    }
    let mut policy = Policy::default();
    match job.quota.as_deref() {
        Some("night") => {
            if let Some(at) = night_wait(t) {
                return Ok(Outcome::Wait(at, "fuera de horario UTC"));
            }
        }
        Some("saving") => {
            policy.reserve = 2500;
            policy.priority = 3500;
            policy.parallel = 1;
        }
        Some("balanced") => {}
        _ => anyhow::bail!(ErrorCode::InvalidRequest),
    }
    if let Some(at) = store.cooldown(b.profile)?.filter(|at| *at > t) {
        return Ok(Outcome::Wait(at, "Retry-After del perfil"));
    }
    let Some(w) = snapshot(store, b, t)? else {
        return Ok(Outcome::Wait(
            t + if preview { 60 } else { 1 },
            "saldo desconocido, bloqueado o caducado",
        ));
    };
    let due = w.reset_at.min(w.observed_at + 300);
    let pool = b.pool();
    let key = Uuid::new_v4().to_string();
    let cost = job.quota_cost.unwrap_or(100);
    let req = Request {
        key: key.clone(),
        instance: Instance {
            id: b.id.to_string(),
            project: store.project_id().into(),
            model: a.model.clone(),
            role: "goal".into(),
        },
        priority: if job.important {
            Priority::Important
        } else {
            Priority::Normal
        },
        cost,
    };
    let Some(decision) = store.admit_call(id, &pool, req, w, policy, dispatch)? else {
        return Ok(Outcome::Paused);
    };
    match decision {
        Decision::Granted => Ok(Outcome::Allow(Charge {
            binding: b.id,
            pool,
            key,
            cost,
            admission: Box::new(a.clone()),
        })),
        Decision::Busy => Ok(Outcome::Wait(
            (t + 5).min(due),
            "concurrencia o reserva pendiente",
        )),
        Decision::Stale => Ok(Outcome::Wait((t + 1).min(due), "lecturas discordantes")),
        Decision::PriorityOnly => Ok(Outcome::Wait(due, "solo trabajo prioritario")),
        _ => Ok(Outcome::Wait(due, "reserva protegida")),
    }
}
pub(super) fn admit(
    store: &mut Store,
    id: i64,
    job: &Job,
    a: &Admission,
    observed: Option<&(String, String)>,
    dispatch: &legion::cycle::Barrier,
) -> Result<Option<Charge>> {
    let b = binding(store, a, job)?;
    if a.adapter == "codex"
        && super::super::usage::record_account(store, observed)? != Some(b.profile)
    {
        store.quota_wait(
            id,
            b.id,
            a,
            None,
            "cuenta de Codex distinta o sin verificar",
            false,
        )?;
        return Ok(None);
    }
    match check(store, id, job, a, &b, Some(dispatch))? {
        Outcome::Paused => return Ok(None),
        Outcome::Allow(c) => return Ok(Some(c)),
        Outcome::Wait(at, msg) => store.quota_wait(id, b.id, a, Some(at), msg, false)?,
        Outcome::Hold(msg) => store.quota_wait(id, b.id, a, None, msg, false)?,
    }
    Ok(None)
}
impl Workspace {
    pub(super) fn managed(&self, store: &Store, job: &Job) -> Result<()> {
        ensure!(
            job.quota.is_some()
                || (!job.important && job.quota_cost.is_none() && job.codex_profile.is_none()),
            ErrorCode::InvalidRequest
        );
        ensure!(
            job.quota_cost
                .is_none_or(|cost| (1..=10000).contains(&cost)),
            ErrorCode::InvalidRequest
        );
        if job.quota.is_some() {
            ensure!(
                job.autonomous && self.quota_roots.contains(&store.cycle_root()?),
                ErrorCode::PermissionDenied
            );
            ensure!(
                matches!(job.quota.as_deref(), Some("balanced" | "saving" | "night")),
                ErrorCode::InvalidRequest
            );
        }
        Ok(())
    }
    fn quota_tick(self: &Arc<Self>, w: &Wait) -> Result<()> {
        let Ok(permit) = self.workers.worker(w.project) else {
            return Ok(());
        };
        let target = self.with_store(|s| {
            select(s, w.project)?;
            if !self.quota_roots.contains(&s.cycle_root()?) {
                return Ok(None);
            }
            let (job, mode, policy): (Job, Mode, legion::effort::Policy) =
                serde_json::from_str(&s.cycle_label(w.goal, State::Paused)?)?;
            self.managed(s, &job)?;
            preflight(s, &job, &mode)?;
            ensure!(
                unchanged(s, &job, &mode)? && policy == s.effort_policy()?,
                ErrorCode::InvalidRequest
            );
            let b = binding(s, &w.admission, &job)?;
            ensure!(b.id == w.binding, ErrorCode::PermissionDenied);
            Ok(Some((b, job, mode, policy)))
        })?;
        let Some((b, job, mode, policy)) = target else {
            return Ok(());
        };
        let deferred = self.with_store(|s| {
            select(s, w.project)?;
            if let Some(t) = s.cooldown(b.profile)?.filter(|at| *at > now().unwrap_or(0)) {
                s.quota_defer(w.goal, Some(t), "Cuota · Retry-After del perfil")?;
                return Ok(true);
            }
            Ok(false)
        })?;
        if deferred {
            return Ok(());
        }
        let expired = self.with_store(|s| Ok(snapshot(s, &b, now()?)?.is_none()))?;
        if b.adapter == "codex" {
            let Ok(_lock) = self.refreshing.try_lock() else {
                return Ok(());
            };
            let salt = self.with_store(|s| s.identity_salt())?;
            let observed = legion_runtime::usage::codex_account(&salt).ok();
            let updated = self.with_store(|s| {
                select(s, w.project)?;
                super::super::usage::record_account(s, observed.as_ref())
            })?;
            ensure!(updated == Some(b.profile), ErrorCode::PermissionDenied);
        } else if expired {
            let Ok(_lock) = self.refreshing.try_lock() else {
                return Ok(());
            };
            let data = read(source(&w.admission.adapter, &w.admission.model)?)
                .ok()
                .map(|s| serde_json::to_string(&s))
                .transpose()?;
            self.with_store(|s| s.record_usage(b.profile, data.as_deref()))?;
        }
        let ready = self.with_store(|s| {
            select(s, w.project)?;
            self.managed(s, &job)?;
            ensure!(
                unchanged(s, &job, &mode)?
                    && policy == s.effort_policy()?
                    && binding(s, &w.admission, &job)?.id == w.binding,
                ErrorCode::InvalidRequest
            );
            let id = w.goal;
            match check(s, id, &job, &w.admission, &b, None)? {
                Outcome::Paused => anyhow::bail!(ErrorCode::InvalidRequest),
                Outcome::Wait(at, msg) => {
                    return s
                        .quota_defer(
                            id,
                            Some(at),
                            &format!("Cuota · {msg} · próxima comprobación UTC {at}"),
                        )
                        .map(|_| None);
                }
                Outcome::Hold(msg) => return s.quota_defer(id, None, msg).map(|_| None),
                Outcome::Allow(_) => {}
            }
            Ok(Some(s.cycle_root()?))
        })?;
        let Some(root) = ready else { return Ok(()) };
        let Ok(_write) = self.writes.write(w.project) else {
            return Ok(());
        };
        ensure!(
            legion::patch::base_digest(&root, &legion::patch::snapshot(&root)?)?
                == w.admission.base,
            ErrorCode::PatchConflict
        );
        self.with_store(|s| {
            select(s, w.project)?;
            ensure!(
                s.cycle_root()? == root
                    && unchanged(s, &job, &mode)?
                    && policy == s.effort_policy()?
                    && binding(s, &w.admission, &job)?.id == w.binding,
                ErrorCode::InvalidRequest
            );
            preflight(s, &job, &mode)?;
            // Older admissions can rely on a pinned split checkpoint. Never
            // infer an empty selection from missing evidence of a recall.
            let admission = w.admission.memory_digest.as_deref();
            let stage = w
                .admission
                .stage
                .as_ref()
                .and_then(|p| p.memory_digest.as_deref());
            if let (Some(a), Some(b)) = (admission, stage) {
                ensure!(a == b, ErrorCode::MemoryConflict);
            }
            let memories = checked_facts(s, job.recall.as_deref(), admission.or(stage))?;
            // Before the first valid plan there is no Stage. Carry already
            // charged calls through a quota wait without resetting attempts.
            let resume = match &w.admission.stage {
                Some(stage) => serde_json::to_value(stage)?,
                None => serde_json::json!(s.quota_calls(w.goal)?),
            };
            let input = serde_json::to_vec(&(root, &job, mode, policy, memories, resume))?;
            s.quota_resume(w)?;
            self.launch(s, w.project, w.goal, input, &job, permit)
        })
    }
    fn process_due_waits(self: &Arc<Self>) {
        let Ok(waits) = self.with_store(|s| s.quota_due(now()?)) else {
            return;
        };
        for w in waits {
            if let Err(error) = self.quota_tick(&w) {
                let _ = self.with_store(|s| {
                    select(s, w.project)?;
                    ensure!(self.quota_roots.contains(&s.cycle_root()?), ErrorCode::PermissionDenied);
                    let reason = if matches!(error.downcast_ref::<ErrorCode>(), Some(ErrorCode::MemoryConflict)) {
                        "Cuota · memory_conflict · la memoria original no se puede verificar. No se repite el paso"
                    } else {
                        "Cuota · base, perfil o configuración no verificable. No se repite el paso"
                    };
                    s.quota_defer(w.goal, None, reason)
                });
            }
        }
    }

    pub(crate) fn scheduled_work(&self) -> Result<bool> {
        if self.quota_roots.is_empty() {
            return Ok(false);
        }
        self.with_store(|store| store.quota_pending(&self.quota_roots))
    }

    pub(crate) fn start_scheduler(self: &Arc<Self>) -> Result<Option<Scheduler>> {
        if self.quota_roots.is_empty() {
            return Ok(None);
        }
        let weak = Arc::downgrade(self);
        let (stop, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("quota".into())
            .spawn(move || {
                use std::sync::mpsc::RecvTimeoutError;
                let interval = std::time::Duration::from_secs(1);
                while let Err(RecvTimeoutError::Timeout) = rx.recv_timeout(interval) {
                    let Some(owner) = weak.upgrade() else { break };
                    owner.process_due_waits();
                }
            })
            .context("No se pudo iniciar el planificador")?;
        Ok(Some(Scheduler {
            stop,
            thread: Some(thread),
        }))
    }
}

// The transport must hold the exclusive profile lease until the last tick has stopped.
pub(crate) struct Scheduler {
    stop: std::sync::mpsc::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Scheduler {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legion_protocol::usage::Window as Meter;
    #[test]
    fn check_all_windows_and_explicit_authorization() {
        let meter = |used, at| Meter {
            group: "test".into(),
            name: "w".into(),
            minutes: None,
            used_percent: used,
            remaining_percent: 100. - used,
            reset_at: Some(at),
            blocked: None,
        };
        let mut s = Snapshot {
            source: Source::Codex,
            observed_at: 20,
            ordinary_usage_allowed: None,
            windows: vec![meter(5., 40), meter(99.001, 600)],
        };
        assert!(limiting(&s, 21).is_none());
        s.ordinary_usage_allowed = Some(true);
        let w = limiting(&s, 21).unwrap();
        assert_eq!((w.used, w.reset_at), (9901, 40));
        assert!(limiting(&s, 40).is_none());
        s.windows[0] = meter(0., 900);
        assert_eq!(limiting(&s, 41).unwrap().used, 9901);
        assert!(limiting(&s, 320).is_none());
        s.windows[0].blocked = Some(true);
        assert_eq!(limiting(&s, 42).unwrap().used, 10000);
    }
    #[test]
    fn midnight_window_is_half_open_utc() {
        assert_eq!(night_wait(6 * 3600), Some(22 * 3600));
        assert_eq!(night_wait(22 * 3600), None);
        assert_eq!(night_wait(86400 + 5 * 3600), None);
    }
}
