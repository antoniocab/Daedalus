//! Additive v1 commands for a persistent local client.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Approve,
    Apply,
    Commit,
    Publish,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Grant {
    pub project: Uuid,
    pub permission: Permission,
    pub remaining_ms: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    Queued,
    Paused,
    Quota,
    Approval,
    Application,
    Applying,
    Uncertain,
}
