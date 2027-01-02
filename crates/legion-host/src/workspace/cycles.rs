mod budget;
mod clock;
use super::{Workspace, failure, goal_reply, worker};
use anyhow::{Result, ensure};
use legion::{
    Mode, State, Store,
    cycle::{Barrier, GoalBoundary},
};
fn team_job(store: &Store, id: i64, state: State) -> Result<(Job, Mode)> {
    let (job, mode, _): (Job, Mode, serde_json::Value) =
        serde_json::from_str(&store.cycle_label(id, state)?)?;
    ensure!(
        job.reviewer.is_none() && matches!(mode, Mode::Team { .. }),
        ErrorCode::UnsupportedRole
    );
    Ok((job, mode))
}
// Resolve the same per-goal snapshot at submission and on every resume.
// Rotation must not grant execution to a coordinator excluded by project policy.
fn goal_mode(mut mode: Mode, job: &Job) -> Result<Mode, ErrorCode> {
    let Some(s) = &job.selection else {
        return legion_runtime::routing::task_mode(mode, job.participate, job.worker.as_deref());
    };
    let Mode::Team { team } = &mut mode else {
        return Err(ErrorCode::UnsupportedRole);
    };
    let worker = job.worker.as_ref().ok_or(ErrorCode::InvalidRequest)?;
    if job.participate
        || !team
            .eligible()
            .map_err(|_| ErrorCode::InvalidRequest)?
            .contains(worker)
    {
        return Err(ErrorCode::PermissionDenied);
    }
    if team.coordinator != s.coordinator {
        let slot = team
            .workers
            .iter_mut()
            .find(|id| **id == s.coordinator)
            .ok_or(ErrorCode::PermissionDenied)?;
        std::mem::swap(slot, &mut team.coordinator);
        if team.role == legion::Role::CoordinateOnly && worker == &team.coordinator {
            return Err(ErrorCode::PermissionDenied);
        }
        team.default_worker = Some(worker.clone());
    }
    Ok(mode)
}
fn unchanged(store: &Store, job: &Job, mode: &Mode) -> Result<bool> {
    let Some(current) = store.mode()? else {
        return Ok(false);
    };
    Ok(goal_mode(current, job).as_ref().ok() == Some(mode))
}

use legion_protocol::{
    ErrorCode, Reply,
    cycle::{CycleOp, Job},
    session::Permission,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

fn selected_facts(store: &Store, query: Option<&str>) -> Result<Vec<legion::Fact>> {
    match query {
        Some(q) => store.recall(q, 2, 12, 2048),
        None => Ok(Vec::new()),
    }
}

fn checked_facts(
    store: &Store,
    query: Option<&str>,
    expected: Option<&str>,
) -> Result<Vec<legion::Fact>> {
    // Older manual checkpoints cannot prove what was in the original prompt.
    ensure!(
        query.is_some() == expected.is_some(),
        ErrorCode::MemoryConflict
    );
    let facts = selected_facts(store, query)?;
    if let Some(expected) = expected {
        ensure!(
            legion::cycle::memory_digest(&facts)? == expected,
            ErrorCode::MemoryConflict
        );
    }
    Ok(facts)
}

fn validate_split(job: &Job, mode: &Mode) -> Result<()> {
    ensure!(
        matches!(
            job.delegation.as_deref(),
            Some("auto" | "propose" | "adaptive")
        ) && job.coordinator_model.is_some()
            && job.worker_model.is_some()
            && job.reviewer.is_none()
            && (job.options.verification == "auto" || job.autonomous)
            && job.options.advisor.is_none()
            && (1..=4).contains(&job.parallel.unwrap_or(2))
            && (3..=10).contains(&job.call_budget.unwrap_or(6))
            && job.agents.len() <= 3,
        ErrorCode::InvalidRequest
    );
    legion_runtime::relay::goal_review(mode, job)?;
    for entry in &job.agents {
        let (id, model) = entry.split_once('/').ok_or(ErrorCode::InvalidRequest)?;
        legion_runtime::adapters::cycle(
            mode,
            job.coordinator_model.as_deref(),
            Some(id),
            Some(model),
        )?;
    }
    Ok(())
}
fn select(store: &mut Store, project: Uuid) -> Result<()> {
    ensure!(store.select_project(project)?, ErrorCode::UnknownProject);
    Ok(())
}

impl Workspace {
    pub fn cycle(
        self: &Arc<Self>,
        project: Uuid,
        op: CycleOp,
        allowed: impl FnOnce(Permission) -> bool,
    ) -> Reply {
        if Permission::cycle(&op).is_some_and(|permission| !allowed(permission)) {
            return Reply::error(ErrorCode::PermissionDenied);
        }
        match op {
            CycleOp::Reconcile { goal, confirm } => {
                return self
                    .reconcile_patch(project, goal, confirm)
                    .unwrap_or_else(failure);
            }
            CycleOp::Apply { goal, token } => {
                return self
                    .apply_patch(project, goal, &token)
                    .unwrap_or_else(failure);
            }
            CycleOp::Run { job } => return self.start(project, *job).unwrap_or_else(failure),
            CycleOp::Continue { goal } => {
                return self.resume(project, goal).unwrap_or_else(failure);
            }
            CycleOp::Switch {
                goal,
                coordinator,
                share_diff,
            } => {
                return self
                    .switch(project, goal, coordinator, share_diff)
                    .unwrap_or_else(failure);
            }
            _ => {}
        }
        self.with_store(|store| {
            select(store, project)?;
            match op {
                CycleOp::Policy { mode } => store.set_delegation_policy(&mode)?,
                CycleOp::Pause { goal } => {
                    if store.quota_control(goal, true)? {
                        return Ok(Reply::Accepted { duplicate: false });
                    }
                    team_job(store, goal, State::Running)?;
                    store.pause_before_review(goal)?;
                }
                CycleOp::Cancel { goal } => {
                    let active = self.active.lock().map_err(|_| ErrorCode::StorageError)?;
                    let flag = active.get(&(project, goal));
                    store.cancel_host_cycle(goal)?;
                    if let Some(flag) = flag {
                        flag.store(true, Ordering::Release);
                    }
                }
                CycleOp::Show { goal, offset } => {
                    let (state, detail) = store
                        .cycle_review(goal)
                        .map_err(|_| ErrorCode::UnknownTask)?;
                    ensure!(
                        offset < detail.len() && detail.is_char_boundary(offset),
                        ErrorCode::InvalidCursor
                    );
                    let end = detail.floor_char_boundary(offset.saturating_add(2048));
                    return Ok(Reply::CycleReview {
                        project,
                        goal,
                        state: state.name().into(),
                        token: legion::patch::token(goal, &detail, &store.approval_salt()?)?,
                        chunk: detail[offset..end].into(),
                        next: (end < detail.len()).then_some(end),
                    });
                }
                CycleOp::Approve { goal, token } => store.approve_receipt(goal, &token)?,
                CycleOp::Reconcile { .. }
                | CycleOp::Apply { .. }
                | CycleOp::Continue { .. }
                | CycleOp::Switch { .. }
                | CycleOp::Run { .. } => unreachable!(),
                CycleOp::Reject { goal } => store.decide_cycle(goal, false, |_| Ok(()))?,
            }
            Ok(Reply::Accepted { duplicate: false })
        })
        .unwrap_or_else(failure)
    }

    fn project_store<T>(
        &self,
        project: Uuid,
        work: impl FnOnce(&mut Store) -> Result<T>,
    ) -> Result<T> {
        self.with_store(|store| {
            select(store, project)?;
            work(store)
        })
    }
    fn reconcile_patch(&self, project: Uuid, goal: i64, confirm: Option<String>) -> Result<Reply> {
        let _slot = self.workers.worker(project)?;
        let _write = self.writes.write(project)?;
        let check = self
            .project_store(project, |s| s.patch_intent(goal))?
            .inspect()
            .map_err(|_| ErrorCode::OperationUncertain)?;
        if let Some(code) = confirm {
            self.project_store(project, |s| s.confirm_recovery(check, &code))?;
            Ok(Reply::Accepted { duplicate: false })
        } else {
            Ok(Reply::PatchRecovery {
                project,
                goal,
                outcome: check.outcome().name().into(),
                confirmation: check.confirmation()?,
            })
        }
    }
    fn apply_patch(&self, project: Uuid, goal: i64, token: &str) -> Result<Reply> {
        let _slot = self.workers.worker(project)?;
        let _write = self.writes.write(project)?;
        let pending = self.project_store(project, |store| store.pending_patch(goal, token))?;
        let checked = pending.check()?;
        let claimed = self.project_store(project, |store| store.claim_patch(checked))?;
        let result = claimed
            .execute()
            .and_then(|applied| self.project_store(project, |s| s.finish_patch(applied)));
        if result.is_err() {
            let observed = self
                .project_store(project, |s| s.patch_intent(goal))?
                .inspect()
                .ok();
            self.project_store(project, |s| {
                s.recover_attempt(goal, observed)?;
                s.recovery_result(goal)
            })?;
        }
        Ok(Reply::Accepted { duplicate: false })
    }

    fn resume(self: &Arc<Self>, project: Uuid, goal: i64) -> Result<Reply> {
        let permit = self.workers.worker(project)?;
        let _write = self.writes.write(project)?;
        let state = self.project_store(project, |store| {
            let (job, mode, policy): (Job, Mode, legion::effort::Policy) =
                serde_json::from_str(&store.cycle_label(goal, State::Paused)?)?;
            ensure!(
                unchanged(store, &job, &mode)? && store.effort_policy()? == policy,
                ErrorCode::InvalidRequest
            );
            self.managed(store, &job)?;
            budget::preflight(store, &job, &mode)?;
            if job.quota.is_some() && store.quota_control(goal, false)? {
                return Ok(None);
            }
            Ok(Some((
                job,
                mode,
                policy,
                store.staged_cycle(goal)?,
                store.cycle_root()?,
            )))
        })?;
        let Some((job, mode, policy, stage, root)) = state else {
            return Ok(Reply::Accepted { duplicate: false });
        };
        validate_split(&job, &mode)?;
        legion_runtime::adapters::cycle(
            &mode,
            job.coordinator_model.as_deref(),
            job.worker.as_deref(),
            job.worker_model.as_deref(),
        )?;

        ensure!(
            legion::patch::base_digest(&root, &legion::patch::snapshot(&root)?)? == stage.base,
            ErrorCode::InvalidRequest
        );
        self.project_store(project, |store| {
            ensure!(
                unchanged(store, &job, &mode)?
                    && store.effort_policy()? == policy
                    && store.cycle_root()? == root
                    && serde_json::to_vec(&store.staged_cycle(goal)?)?
                        == serde_json::to_vec(&stage)?,
                ErrorCode::InvalidRequest
            );
            // Revalidate under the catalog lock before spending the checkpoint.
            budget::preflight(store, &job, &mode)?;
            let memories =
                checked_facts(store, job.recall.as_deref(), stage.memory_digest.as_deref())?;
            let input = serde_json::to_vec(&(&root, &job, &mode, &policy, memories, &stage))?;
            store.continue_cycle(goal, job.autonomous)?;
            self.launch(store, project, goal, input, &job, permit)?;
            Ok(Reply::Accepted { duplicate: false })
        })
    }
    fn switch(
        self: &Arc<Self>,
        project: Uuid,
        goal: i64,
        coordinator: String,
        share_diff: bool,
    ) -> Result<Reply> {
        let permit = self.workers.worker(project)?;
        let _write = self.writes.write(project)?;
        let (job, mode, point, root) = self.project_store(project, |store| {
            let (job, mode) = team_job(store, goal, State::Paused)?;
            ensure!(unchanged(store, &job, &mode)?, ErrorCode::InvalidRequest);
            Ok((job, mode, store.paused_cycle(goal)?, store.cycle_root()?))
        })?;
        ensure!(
                        !job.agents.iter().any(|a| a.split_once('/').map(|x| x.0)
                            == coordinator.split_once('/').map(|x| x.0)),
                        ErrorCode::PermissionDenied
                    );
        let route =
            legion_runtime::relay::replacement(&mode, &point.worker, &coordinator, share_diff)?;
        let r = &point.receipt;
        route.packet(
            &r.task,
            &legion::cycle::Checked {
                diff: r.result.diff.clone(),
                evidence: r.result.evidence.clone(),
            },
        )?;
        legion::patch::expected(&root, r)?;
        let input = serde_json::to_vec(&(&point, &mode, &coordinator))?;

        self.project_store(project, |store| {
            ensure!(
                unchanged(store, &job, &mode)?
                    && store.cycle_root()? == root
                    && serde_json::to_vec(&store.paused_cycle(goal)?)?
                        == serde_json::to_vec(&point)?,
                ErrorCode::InvalidRequest
            );
            store.resume_review(goal, &coordinator)?;
            self.launch(store, project, goal, input, &job, permit)?;
            Ok(Reply::Accepted { duplicate: false })
        })
    }

    fn start(self: &Arc<Self>, project: Uuid, mut job: Job) -> Result<Reply> {
        let thread = job.thread.take();
        ensure!(
            !job.key.trim().is_empty()
                && !job.task.trim().is_empty()
                && job.task.len() <= 8000
                && !job.files.is_empty()
                && (1..=4).contains(&job.attempts)
                && (1..=3600).contains(&job.time_budget.unwrap_or(3600))
                && job
                    .subtask_timeout
                    .is_none_or(|n| (1..=job.time_budget.unwrap_or(3600)).contains(&n))
                && job.coordinator_model.is_some() == job.worker_model.is_some()
                && (job.worker.is_none() || job.worker_model.is_some())
                && matches!(
                    job.options.verification.as_str(),
                    "auto" | "assisted" | "manual"
                ),
            ErrorCode::InvalidRequest
        );
        ensure!(
            job.selection.is_none()
                || (job.autonomous
                    && (matches!(job.delegation.as_deref(), Some("auto" | "propose"))
                        || (job.share_inputs && job.delegation.as_deref() == Some("adaptive")))),
            ErrorCode::InvalidRequest
        );
        let (mode, delegation, known) = self.project_store(project, |store| {
            self.managed(store, &job)?;
            Ok((
                store.mode()?.ok_or(ErrorCode::InvalidRequest)?,
                store.delegation_policy()?,
                store.has_cycle_key(&job.key)?,
            ))
        })?;
        let permit = if known {
            None
        } else {
            Some(self.workers.worker(project)?)
        };
        let mode = goal_mode(mode, &job)?;
        if job.delegation.is_none() && job.coordinator_model.is_some() && job.reviewer.is_none() {
            let policy = &delegation;
            if job.autonomous && policy == "manual" {
                job.delegation = Some("propose".into());
            } else if policy == "adaptive"
                && !job.autonomous
                && (job.options.verification != "auto" || job.options.advisor.is_some())
            {
                // Assisted and manual verification have their own call contract.
                job.delegation = Some("manual".into());
            } else if policy != "manual" {
                job.delegation = Some(policy.clone());
            }
        }
        if job.autonomous
            && job.options.verification == "assisted"
            && job.delegation.as_deref() == Some("adaptive")
        {
            // Keep the advisor inside a metered planning turn, even for simple tasks.
            job.delegation = Some("auto".into());
        }
        if job.quota.is_some() && job.delegation.as_deref() == Some("adaptive") {
            // Fixed routes lack durable pre-dispatch checkpoints.
            job.delegation = Some("auto".into());
        }
        let adaptive = job.delegation.as_deref() == Some("adaptive");
        let split = matches!(job.delegation.as_deref(), Some("auto" | "propose"));
        ensure!(
            !job.autonomous || split || adaptive,
            ErrorCode::InvalidRequest
        );
        if split && !job.autonomous {
            // One plan, one call per branch and one final review. Never retry a whole tree.
            job.attempts = 1;
        } else if !split && !adaptive {
            ensure!(
                matches!(job.delegation.as_deref(), None | Some("manual"))
                    && job.agents.is_empty()
                    && job.call_budget.is_none()
                    && job.parallel.is_none()
                    && job.subtask_timeout.is_none(),
                ErrorCode::InvalidRequest
            );
        }
        if !known {
            if split || adaptive {
                validate_split(&job, &mode)?;
            }
            let root = self.project_store(project, |store| store.cycle_root())?;
            super::git::check_cycle(&root, &job.files, &job.context)?;
            let worker = legion_runtime::adapters::cycle(
                &mode,
                job.coordinator_model.as_deref(),
                job.worker.as_deref(),
                job.worker_model.as_deref(),
            )?;
            legion_runtime::relay::review_route(
                &mode,
                &worker,
                job.reviewer.as_deref(),
                job.share_diff,
                job.attempts,
            )?;
        }
        let routing = if adaptive {
            use legion::adaptive::{Route, decide};
            let budget = job.call_budget.unwrap_or(6);
            let files = job
                .files
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            let decision = decide(
                &job.task,
                files,
                job.attempts,
                budget,
                job.parallel.unwrap_or(2),
            );
            // Persist the resolved route with the job. Continue never reroutes a saved plan.
            job.autonomous = decision.route != Route::Fixed;
            job.call_budget = Some(budget);
            let (label, width) = match decision.route {
                Route::Fixed => ("fijo", 1),
                Route::Autonomous => ("autónomo", 1),
                Route::Parallel(n) => ("paralelo", n),
            };
            job.parallel = Some(width);
            let level = match decision.complexity {
                legion::effort::Complexity::Simple => "simple",
                legion::effort::Complexity::Standard => "estándar",
                legion::effort::Complexity::Complex => "compleja",
            };
            Some(format!(
                "Adaptativo · {label} · complejidad {level} · archivos {files} · tareas máximas {width} · límite de llamadas {budget} · {}",
                decision.reason
            ))
        } else {
            None
        };
        self.project_store(project, |store| {
            ensure!(
                unchanged(store, &job, &mode)? && store.delegation_policy()? == delegation,
                ErrorCode::InvalidRequest
            );
            self.managed(store, &job)?;
            if !known {
                budget::preflight(store, &job, &mode)?;
            }
            let policy = store.effort_policy()?;
            let label = serde_json::to_string(&(&job, &mode, &policy))?;
            let memories = selected_facts(store, job.recall.as_deref())?;
            let input =
                serde_json::to_vec(&(store.cycle_root()?, &job, mode, policy, memories, ()))?;
            let (mut goal, created) = store.claim_cycle_in_thread(&label, &job.key, thread)?;
            goal.objective = job.task.clone();
            if created {
                if let Some(detail) = routing {
                    store.cycle_progress(goal.id, &detail)?;
                }
                self.launch(
                    store,
                    project,
                    goal.id,
                    input,
                    &job,
                    permit.ok_or(ErrorCode::StorageError)?,
                )?;
            }
            Ok(goal_reply(project, goal, !created))
        })
    }
    fn close_cycle(
        &self,
        project: Uuid,
        id: i64,
        flag: &Arc<AtomicBool>,
        elapsed_ms: u64,
        charge: Option<&budget::Charge>,
        result: &Result<(String, Vec<legion::Edge>)>,
    ) {
        let commit = |outcome: &Result<_>| {
            self.project_store(project, |store| {
                let mut active = self.active.lock().map_err(|_| ErrorCode::StorageError)?;
                if active
                    .get(&(project, id))
                    .is_none_or(|current| !Arc::ptr_eq(current, flag))
                {
                    // A pause already retired this generation.
                    return Ok(());
                }
                store.close_worker(
                    id,
                    elapsed_ms,
                    outcome,
                    charge,
                    flag.load(Ordering::Acquire),
                )?;
                active.remove(&(project, id));
                Ok(())
            })
        };
        // Release both locks while backing off. Cancellation or an intervening
        // new generation takes precedence over a delayed completion.
        for delay in [0, 100, 250, 500] {
            if delay != 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            match commit(result) {
                Ok(()) => return,
                Err(error) if error.is::<rusqlite::Error>() => {
                    if delay == 0 {
                        eprintln!("Reintentando cierre del ciclo #{id}");
                    }
                }
                Err(_) => break,
            }
        }
        // A broken receipt or evidence write must not leave a phantom worker.
        // Never reconstruct a successful review from a partial commit.
        let failed = Err(anyhow::anyhow!(
            "No se pudo persistir el resultado. No se repite la ejecución"
        ));
        if commit(&failed).is_err() {
            if let Ok(mut active) = self.active.lock()
                && active
                    .get(&(project, id))
                    .is_some_and(|current| Arc::ptr_eq(current, flag))
            {
                active.remove(&(project, id));
            }
            eprintln!("Cierre pendiente de recuperación al reiniciar el host · ciclo #{id}");
        }
    }

    fn launch(
        self: &Arc<Self>,
        store: &mut Store,
        project: Uuid,
        id: i64,
        input: Vec<u8>,
        job: &Job,
        permit: super::slots::Permit,
    ) -> Result<()> {
        let clock = match clock::Clock::start(
            store,
            id,
            job.time_budget.unwrap_or(3600),
            job.subtask_timeout,
        ) {
            Ok(clock) => clock,
            Err(e) => {
                store.finish_host_cycle(id, Err(e))?;
                return Err(ErrorCode::ClockStartFailed.into());
            }
        };
        let flag = Arc::new(AtomicBool::new(false));
        self.active
            .lock()
            .map_err(|_| ErrorCode::StorageError)?
            .insert((project, id), flag.clone());
        let owner = Arc::clone(self);
        let spawn = std::thread::Builder::new().spawn(move || {
            let _permit = permit;
            let mut charge: Option<budget::Charge> = None;
            let mut pending = None;
            let result = worker::run(
                &input,
                &flag,
                || {
                    clock.check()?;
                    if clock.needs_slice() {
                        owner.with_store(|store| {
                            select(store, project)?;
                            ensure!(!flag.load(Ordering::Acquire), "Cancelado");
                            clock.reserve(store, id)
                        })?;
                    }
                    clock.check()
                },
                |point| {
                    // Verify the live account outside the shared catalog lock before each launch.
                    let observed = if let Barrier::Admission(a) = &point
                        && a.adapter == "codex"
                    {
                        let salt = owner.with_store(|s| {
                            select(s, project)?;
                            let (job, _) = team_job(s, id, State::Running)?;
                            ensure!(job.quota.is_some(), ErrorCode::PermissionDenied);
                            owner.managed(s, &job)?;
                            s.identity_salt()
                        })?;
                        let _guard = owner
                            .refreshing
                            .lock()
                            .map_err(|_| ErrorCode::StorageError)?;
                        legion_runtime::usage::codex_account(&salt).ok()
                    } else {
                        None
                    };
                    owner.with_store(|store| {
                        select(store, project)?;
                        let (job, mode) = team_job(store, id, State::Running)?;
                        let changed = !unchanged(store, &job, &mode)?;
                        clock.check()?;
                        // Admission identifies the account. Only the following
                        // dispatch barrier can authorize and charge the call.
                        let dispatch = job.quota.is_some() && (matches!(point, Barrier::Verified(_))
                            || matches!(point, Barrier::Goal(step) if !matches!(step, GoalBoundary::Stalled)));
                        ensure!(pending.is_some() == dispatch, ErrorCode::InvalidRequest);
                        if matches!(
                            point,
                            Barrier::Admission(_)
                                | Barrier::GoalStage(_)
                                // Duplicate patches stall before admission. A pending
                                // charge at this boundary belongs to a completed call.
                                | Barrier::Goal(GoalBoundary::Stalled)
                        ) && let Some(previous) = &charge
                        {
                            store.settle_call(&previous.pool, previous.key.clone(), previous.cost)?;
                            charge = None;
                        }
                        let pause = match point {
                            Barrier::Admission(a) => {
                                ensure!(job.quota.is_some() && !changed, ErrorCode::InvalidRequest);
                                owner.managed(store, &job)?;
                                pending = Some((a.clone(), observed));
                                false
                            }
                            _ if dispatch => {
                                ensure!(!changed && charge.is_none(), ErrorCode::InvalidRequest);
                                owner.managed(store, &job)?;
                                let (a, account) = pending.take().ok_or(ErrorCode::InvalidRequest)?;
                                charge = budget::admit(store, id, &job, &a, account.as_ref(), point)?;
                                charge.is_none()
                            }
                            Barrier::Verified(p) if job.autonomous => {
                                store.verified_goal(id, p, changed)?
                            }
                            Barrier::Verified(p) => {
                                store.verified_cycle(id, p, changed)?
                            }
                            Barrier::Goal(GoalBoundary::Wave(_))
                                if !job.autonomous && job.subtask_timeout.is_some() =>
                            {
                                ensure!(!changed, ErrorCode::InvalidRequest);
                                false
                            }
                            Barrier::Goal(step) if job.autonomous => {
                                store.goal_boundary(id, step, changed)?
                            }
                            Barrier::GoalStage(p) if job.autonomous => store
                                .stage_goal(
                                    id,
                                    p,
                                    changed
                                        || (p.completed.is_empty() && p.retries.iter().all(|r|matches!(r,legion::subtasks::Retry::Plan))
                                            && job.delegation.as_deref() == Some("propose")),
                                )?,
                            Barrier::Goal(_)
                            | Barrier::GoalStage(_) => {
                                anyhow::bail!("Objetivo no autorizado")
                            }
                            Barrier::Stage(p) => store.stage_cycle(
                                id,
                                p,
                                changed
                                    || (p.completed.is_empty()
                                        && job.delegation.as_deref() == Some("propose")),
                            )?,
                        };
                        if pause {
                            ensure!(charge.is_none(), ErrorCode::InvalidRequest);
                            // Drop the worker without acknowledging the barrier. A new
                            // grant may immediately start another worker for this ID.
                            flag.store(true, Ordering::Release);
                            owner
                                .active
                                .lock()
                                .map_err(|_| ErrorCode::StorageError)?
                                .remove(&(project, id));
                            clock.settle(store, id)?;
                            anyhow::bail!("Ciclo pausado")
                        }
                        clock.check()?;
                        clock.boundary(point);
                        Ok(())
                    })
                },
                |line| {
                    owner.with_store(|store| {
                        select(store, project)?;
                        store.cycle_progress(id, line)
                    })
                },
            );
            // The supervisor reaped the process. Freeze the clock before any
            // storage backoff and retain the result until the commit succeeds.
            owner.close_cycle(project, id, &flag, clock.charge(), charge.as_ref(), &result);
        });
        if let Err(e) = spawn {
            self.active
                .lock()
                .map_err(|_| ErrorCode::StorageError)?
                .remove(&(project, id));
            store.finish_host_cycle(id, Err(e.into()))?;
            return Err(ErrorCode::InternalError.into());
        }
        Ok(())
    }
}

#[test]
fn empty_recall_is_pinned_and_legacy_recall_fails_closed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut store = Store::open(&dir.path().join("test.sqlite3"), dir.path())?;
    let query = Some("legiontest");
    let empty = legion::cycle::memory_digest(&[])?;
    assert!(checked_facts(&store, query, Some(&empty))?.is_empty());
    assert!(checked_facts(&store, query, None).is_err());
    store.remember("unrelated", "decision", "other")?;
    assert!(checked_facts(&store, query, Some(&empty))?.is_empty());
    store.remember("legiontest", "decision", "newfact")?;
    assert!(checked_facts(&store, query, Some(&empty)).is_err());
    assert!(checked_facts(&store, None, None)?.is_empty());
    Ok(())
}

#[test]
fn goal_rotation_stays_inside_project_permissions() -> Result<()> {
    let saved = Mode::Team {
        team: legion::Team {
            coordinator: "opencode".into(),
            workers: vec!["codex".into(), "claude".into()],
            default_worker: Some("codex".into()),
            role: legion::Role::CoordinateOnly,
        },
    };
    let mut job: Job = serde_json::from_value(serde_json::json!({
        "task":"test","key":"test","files":[],"context":[],"attempts":2,
        "worker":"claude","worker_model":"sonnet","coordinator_model":"luna",
        "autonomous":true,"delegation":"auto",
        "selection":{"coordinator":"codex","coordinator_effort":"auto","worker_effort":"low",
          "review_adapter":"opencode","review_model":"opencode/test","review_effort":"medium","share_review":true}
    }))?;
    let rotated = goal_mode(saved.clone(), &job)?;
    assert!(matches!(&rotated,Mode::Team{team} if team.coordinator=="codex"));
    assert!(matches!(&saved,Mode::Team{team} if team.coordinator=="opencode"));
    for denied in ["codex", "opencode", "api"] {
        job.worker = Some(denied.into());
        assert_eq!(
            goal_mode(saved.clone(), &job),
            Err(ErrorCode::PermissionDenied)
        );
    }
    job.worker = Some("claude".into());
    job.selection.as_mut().unwrap().coordinator = "api".into();
    assert_eq!(goal_mode(saved, &job), Err(ErrorCode::PermissionDenied));
    job.selection.as_mut().unwrap().coordinator = "codex".into();
    job.share_inputs = true;
    for policy in ["auto", "propose", "adaptive"] {
        job.delegation = Some(policy.into());
        assert!(validate_split(&job, &rotated).is_ok());
    }
    job.selection.as_mut().unwrap().share_review = false;
    assert!(matches!(
        legion_runtime::relay::goal_review(&rotated, &job),
        Err(ErrorCode::PermissionDenied)
    ));
    Ok(())
}
