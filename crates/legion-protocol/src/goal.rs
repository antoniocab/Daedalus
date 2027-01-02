//! Public goal projection. Actions describe the domain, never proof of authority.
use crate::session::Permission;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Manual,
    Pilot,
    Delegation,
    Cycle,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Queued,
    ManualPause,
    Running,
    Planning,
    Ready,
    Executing,
    Diagnosing,
    Repairing,
    Reviewing,
    ResumePlan,
    AwaitingCoordinator,
    DispatchUncertain,
    Stalled,
    Quota,
    QuotaHold,
    Approval,
    Application,
    Applying,
    Reconcile,
    Applied,
    Rejected,
    Failed,
    Cancelled,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    #[serde(rename = "goal.pause")]
    Pause,
    #[serde(rename = "goal.resume")]
    Resume,
    #[serde(rename = "goal.cancel")]
    Cancel,
    #[serde(rename = "cycle.pause")]
    CyclePause,
    #[serde(rename = "cycle.continue")]
    Continue,
    #[serde(rename = "cycle.switch")]
    Switch,
    #[serde(rename = "cycle.cancel")]
    CycleCancel,
    #[serde(rename = "cycle.show")]
    Show,
    #[serde(rename = "cycle.approve")]
    Approve,
    #[serde(rename = "cycle.reject")]
    Reject,
    #[serde(rename = "cycle.apply")]
    Apply,
    #[serde(rename = "cycle.reconcile")]
    Reconcile,
    #[serde(rename = "cycle.reconcile_confirm")]
    Confirm,
}
impl Action {
    pub fn permission(self) -> Option<Permission> {
        Some(match self {
            Self::CyclePause => Permission::Pause,
            Self::Continue => Permission::Continue,
            Self::CycleCancel => Permission::Cancel,
            Self::Switch => Permission::Switch,
            Self::Approve => Permission::Approve,
            Self::Reject => Permission::Reject,
            Self::Apply | Self::Confirm => Permission::Apply,
            Self::Pause | Self::Resume | Self::Cancel | Self::Show | Self::Reconcile => {
                return None;
            }
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Progress {
    pub events: u64,
    pub quota_calls: u64,
    pub completed: Option<u64>,
    pub total: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PlannedTask {
    pub task: String,
    pub files: Vec<String>,
    pub after: Vec<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct View {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan: Vec<PlannedTask>,
    pub uuid: Uuid,
    pub kind: Kind,
    pub thread: Option<Uuid>,
    pub objective: String,
    /// Next UTF-8 byte offset, never a character index.
    pub next: Option<usize>,
    pub phase: Phase,
    pub pause_requested: bool,
    pub scheduled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reserve_protected: bool,
    pub progress: Progress,
    pub actions: Vec<Action>,
    pub authorized: Vec<Action>,
}
