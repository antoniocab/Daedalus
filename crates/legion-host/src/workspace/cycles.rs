use super::{Workspace, failure, goal_reply, worker};
use anyhow::{Result, ensure};
use legion::Store;
use legion_protocol::{
    ErrorCode, Reply,
    capabilities::{Capabilities, EngineCapability as Cap},
    cycle::{CycleOp, Job},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

fn select(store: &mut Store, project: Uuid) -> Result<()> {
    ensure!(store.select_project(project)?, ErrorCode::UnknownProject);
    Ok(())
}

impl Workspace {
    pub fn cycle(self: &Arc<Self>, project: Uuid, op: CycleOp, session: &Capabilities) -> Reply {
        let permissions = &session.permissions;
        let allowed = match op {
            CycleOp::Run { .. } | CycleOp::Cancel { .. } => {
                session.engine.contains(&Cap::RunCycles)
            }
            CycleOp::Show { .. } => true,
            CycleOp::Approve { .. } | CycleOp::Reject { .. } => {
                session.engine.contains(&Cap::Decisions) && permissions.approve
            }
            CycleOp::Apply { .. } => session.engine.contains(&Cap::Decisions) && permissions.apply,
        };
        if !allowed {
            return Reply::error(ErrorCode::PermissionDenied);
        }
        self.with_store(|store| {
            select(store, project)?;
            match op {
                CycleOp::Run { job } => return self.start(store, project, *job),
                CycleOp::Cancel { goal } => {
                    let active = self.active.lock().map_err(|_| ErrorCode::StorageError)?;
                    let flag = active.get(&(project, goal)).ok_or(ErrorCode::NotActive)?;
                    store.cancel_host_cycle(goal)?;
                    flag.store(true, Ordering::Release);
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
                CycleOp::Apply { goal, token } => store.apply_receipt(goal, &token)?,
                CycleOp::Reject { goal } => store.decide_cycle(goal, false, |_| Ok(()))?,
            }
            Ok(Reply::Accepted { duplicate: false })
        })
        .unwrap_or_else(failure)
    }

    fn start(self: &Arc<Self>, store: &mut Store, project: Uuid, job: Job) -> Result<Reply> {
        ensure!(
            !job.key.trim().is_empty()
                && !job.task.trim().is_empty()
                && job.task.len() <= 8000
                && !job.files.is_empty()
                && (1..=4).contains(&job.attempts)
                && job.coordinator_model.is_some() == job.worker_model.is_some()
                && (job.worker.is_none() || job.worker_model.is_some())
                && matches!(
                    job.options.verification.as_str(),
                    "auto" | "assisted" | "manual"
                ),
            ErrorCode::InvalidRequest
        );
        let mode = legion_host::routing::task_mode(
            store.mode()?.ok_or(ErrorCode::InvalidRequest)?,
            job.participate,
            job.worker.as_deref(),
        )?;
        if !store.has_cycle_key(&job.key)? {
            let worker = legion_host::adapters::cycle(
                &mode,
                job.coordinator_model.as_deref(),
                job.worker.as_deref(),
                job.worker_model.as_deref(),
            )?;
            legion_host::relay::review_route(
                &mode,
                &worker,
                job.reviewer.as_deref(),
                job.share_diff,
                job.attempts,
            )?;
        }
        let policy = store.effort_policy()?;
        let label = serde_json::to_string(&(&job, &mode, &policy))?;
        let memories = match &job.recall {
            Some(q) => store.recall(q, 2, 12, 2048)?,
            None => vec![],
        };
        let input = serde_json::to_vec(&(store.cycle_root()?, &job, mode, policy, memories))?;
        let (goal, created) = store.claim_host_cycle(&label, &job.key)?;
        if created {
            let id = goal.id;
            let flag = Arc::new(AtomicBool::new(false));
            self.active
                .lock()
                .map_err(|_| ErrorCode::StorageError)?
                .insert((project, id), flag.clone());
            let owner = Arc::clone(self);
            let spawn = std::thread::Builder::new().spawn(move || {
                let result = worker::run(&input, &flag, |line| {
                    owner.with_store(|store| {
                        select(store, project)?;
                        store.cycle_progress(id, line)
                    })
                });
                if owner
                    .with_store(|store| {
                        select(store, project)?;
                        owner
                            .active
                            .lock()
                            .map_err(|_| ErrorCode::StorageError)?
                            .remove(&(project, id));
                        if !flag.load(Ordering::Acquire) {
                            store.finish_host_cycle(id, result)?;
                        }
                        Ok(())
                    })
                    .is_err()
                {
                    eprintln!("No se pudo cerrar el ciclo #{id}");
                }
            });
            if let Err(e) = spawn {
                self.active
                    .lock()
                    .map_err(|_| ErrorCode::StorageError)?
                    .remove(&(project, id));
                store.finish_host_cycle(id, Err(e.into()))?;
                return Err(ErrorCode::InternalError.into());
            }
        }
        Ok(goal_reply(project, goal, !created))
    }
}
