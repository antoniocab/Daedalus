//! One project-scoped read. Checkpoints, labels and receipts stay inside the host.
use super::{Workspace, failure};
use anyhow::{Result, ensure};
use legion::{GoalStatus, State, Store};
use legion_protocol::{
    ErrorCode, Reply,
    goal::{Action as A, Kind, Phase as P, Progress, View},
    session::{Permission, WaitReason as W},
};
use uuid::Uuid;

fn select(store: &mut Store, project: Uuid) -> Result<()> {
    ensure!(store.select_project(project)?, ErrorCode::UnknownProject);
    Ok(())
}

// Even six-byte JSON escapes leave space for the metadata in a v1 frame.
fn page(text: &str, offset: usize) -> Result<(String, Option<usize>)> {
    ensure!(
        text.is_char_boundary(offset) && (offset == 0 || offset < text.len()),
        ErrorCode::InvalidCursor
    );
    let end = text.floor_char_boundary(offset.saturating_add(2048));
    Ok((
        text[offset..end].to_owned(),
        (end < text.len()).then_some(end),
    ))
}

pub(super) fn text(
    store: &mut Store,
    project: Uuid,
    goal: i64,
    uuid: Uuid,
    offset: usize,
) -> Result<Reply> {
    select(store, project)?;
    let (chunk, next) = page(&store.goal_text(goal, uuid)?, offset)?;
    Ok(Reply::GoalText {
        project,
        goal,
        uuid,
        offset,
        chunk,
        next,
    })
}

// Branch on durable states, never on a translated event description. Terminal
// states take precedence over checkpoint rows retained for diagnosis.
fn phase(s: &GoalStatus, scheduler: bool) -> (P, Option<W>, Vec<A>) {
    let checkpoint = s.phase.as_deref().unwrap_or("");
    match s.state {
        State::Cancelled => (P::Cancelled, None, vec![]),
        State::Applied => (P::Applied, None, vec![]),
        State::Rejected => (P::Rejected, None, vec![]),
        State::Failed if checkpoint == "review_uncertain" => {
            (P::DispatchUncertain, Some(W::Uncertain), vec![])
        }
        State::Failed => (P::Failed, None, vec![]),
        State::Queued if s.kind != "cycle" => {
            (P::Queued, Some(W::Queued), vec![A::Pause, A::Cancel])
        }
        State::Queued => (P::Unavailable, None, vec![]),
        State::Paused if s.kind != "cycle" => {
            (P::ManualPause, Some(W::Paused), vec![A::Resume, A::Cancel])
        }
        State::Paused => match checkpoint {
            "quota" => (
                P::Quota,
                Some(W::Quota),
                vec![A::CyclePause, A::CycleCancel],
            ),
            "quota_hold" => (
                P::QuotaHold,
                Some(W::Paused),
                if scheduler {
                    vec![A::Continue, A::CycleCancel]
                } else {
                    vec![A::CycleCancel]
                },
            ),
            "split" => (
                P::ResumePlan,
                Some(W::Paused),
                if !s.metered || scheduler {
                    vec![A::Continue, A::CycleCancel]
                } else {
                    vec![A::CycleCancel]
                },
            ),
            "paused" => (
                P::AwaitingCoordinator,
                Some(W::Paused),
                vec![A::Switch, A::CycleCancel],
            ),
            "blocked" => (
                P::DispatchUncertain,
                Some(W::Uncertain),
                vec![A::CycleCancel],
            ),
            "stalled" => (P::Stalled, Some(W::Paused), vec![A::CycleCancel]),
            _ => (P::Unavailable, Some(W::Paused), vec![]),
        },
        State::Running => {
            let mut actions = vec![];
            if s.hosted {
                if s.team
                    && matches!(
                        checkpoint,
                        "" | "working"
                            | "ready"
                            | "planning"
                            | "executing"
                            | "diagnosing"
                            | "repairing"
                    )
                {
                    actions.push(A::CyclePause);
                }
                actions.push(A::CycleCancel);
            }
            let stage = match checkpoint.strip_suffix("_requested").unwrap_or(checkpoint) {
                "planning" => P::Planning,
                "ready" => P::Ready,
                "executing" => P::Executing,
                "diagnosing" => P::Diagnosing,
                "repairing" => P::Repairing,
                "sent" | "goal_sent" => P::Reviewing,
                _ => P::Running,
            };
            (stage, None, actions)
        }
        State::Review if s.kind != "cycle" => (P::Unavailable, None, vec![]),
        State::Review if s.receipt_unavailable => (P::Unavailable, Some(W::Uncertain), vec![]),
        State::Review if s.uncertain => (
            P::Reconcile,
            Some(W::Uncertain),
            vec![A::Show, A::Reconcile, A::Confirm],
        ),
        State::Review if s.applying => (P::Applying, Some(W::Applying), vec![A::Show]),
        State::Review if s.approved => (
            P::Application,
            Some(W::Application),
            vec![A::Show, A::Apply, A::Reject],
        ),
        State::Review => (
            P::Approval,
            Some(W::Approval),
            vec![A::Show, A::Approve, A::Reject],
        ),
    }
}

impl Workspace {
    pub(crate) fn goal_view(
        &self,
        project: Uuid,
        goal: i64,
        allowed: impl Fn(Permission) -> bool,
    ) -> Reply {
        self.with_store(|store| {
            select(store, project)?;
            let s = store.goal_status(goal)?;
            let scheduler = self.quota_roots.contains(&store.cycle_root()?);
            let retry_at = s.retry_at.filter(|_| scheduler);
            let (phase, waiting, actions) = phase(&s, scheduler);
            let authorized = actions
                .iter()
                .copied()
                .filter(|a| a.permission().is_none_or(&allowed))
                .collect();
            let kind = match s.kind.as_str() {
                "cycle" => Kind::Cycle,
                "manual" => Kind::Manual,
                "pilot" => Kind::Pilot,
                "delegation" => Kind::Delegation,
                _ => return Err(ErrorCode::StorageError.into()),
            };
            let (objective, next) = page(&s.objective, 0)?;
            // Show only the grants and dependencies before the first dispatch.
            let plan = if matches!(phase, P::ResumePlan) && s.completed == Some(0) {
                store
                    .staged_cycle(goal)?
                    .plan
                    .tasks
                    .into_iter()
                    .map(|t| legion_protocol::goal::PlannedTask {
                        task: t.task,
                        files: t.files,
                        after: t.after,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let view = View {
                plan,
                uuid: s.uuid,
                thread: s.thread,
                objective,
                next,
                kind,
                phase,
                pause_requested: s.state == State::Running
                    && s.phase
                        .as_deref()
                        .is_some_and(|p| p == "requested" || p.ends_with("_requested")),
                scheduled: retry_at.is_some(),
                reserve_protected: s.reserve_protected,
                progress: Progress {
                    events: s.events,
                    quota_calls: s.quota_calls,
                    completed: s.completed,
                    total: s.total,
                },
                actions,
                authorized,
            };
            Ok(Reply::GoalStatus {
                project,
                goal,
                state: s.state.name().into(),
                last_seq: s.last_seq,
                waiting,
                retry_at,
                view: Some(Box::new(view)),
            })
        })
        .unwrap_or_else(failure)
    }
}
