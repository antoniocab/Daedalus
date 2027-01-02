//! Project cycles are distinct from the sandboxed diagnostic queue.
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub share_inputs: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<RoleSelection>,
    /// Local origin only. The host strips this before preparing worker input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<uuid::Uuid>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub autonomous: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_cost: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_profile: Option<uuid::Uuid>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub important: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegation: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_budget: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_budget: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtask_timeout: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel: Option<usize>,

    pub task: String,
    pub key: String,
    pub files: Vec<String>,
    pub context: Vec<String>,
    pub attempts: u8,
    pub recall: Option<String>,
    pub coordinator_model: Option<String>,
    pub worker: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub participate: bool,
    pub worker_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub share_diff: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub record_versions: bool,
    #[serde(default)]
    pub options: Options,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleSelection {
    pub coordinator: String,
    pub coordinator_effort: String,
    pub worker_effort: String,
    pub review_adapter: String,
    pub review_model: String,
    pub review_effort: String,
    pub share_review: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(default = "auto")]
    pub verification: String,
    pub advisor: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum CycleOp {
    Policy {
        mode: String,
    },
    Continue {
        goal: i64,
    },
    Run {
        job: Box<Job>,
    },
    Pause {
        goal: i64,
    },
    Switch {
        goal: i64,
        coordinator: String,
        share_diff: bool,
    },
    Cancel {
        goal: i64,
    },
    Show {
        goal: i64,
        offset: usize,
    },
    Approve {
        goal: i64,
        token: String,
    },
    Apply {
        goal: i64,
        token: String,
    },
    Reconcile {
        goal: i64,
        confirm: Option<String>,
    },
    Reject {
        goal: i64,
    },
}
fn auto() -> String {
    "auto".into()
}
impl Default for Options {
    fn default() -> Self {
        Self {
            verification: auto(),
            advisor: None,
        }
    }
}
