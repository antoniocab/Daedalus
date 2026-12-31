//! Account snapshots contain no provider credentials, raw responses or prompts.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Codex,
    Opencode,
    Claude,
}
impl Source {
    pub fn adapter(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Opencode => "opencode",
            Self::Claude => "claude",
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Window {
    pub group: String,
    pub name: String,
    pub minutes: Option<u64>,
    pub used_percent: f64,
    pub remaining_percent: f64,
    pub reset_at: Option<u64>,
    pub blocked: Option<bool>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub source: Source,
    pub observed_at: u64,
    pub ordinary_usage_allowed: Option<bool>,
    pub windows: Vec<Window>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Unknown,
    NotMetered,
    Observed,
    Stale,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Account {
    pub adapter: String,
    pub profile: Uuid,
    pub aliases: Vec<String>,
    pub state: State,
    pub age_secs: Option<u64>,
    pub snapshot: Option<Snapshot>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    /// The running host was explicitly started with this project as a quota root.
    #[serde(default)]
    pub scheduler_enabled: bool,
    pub checked_at: u64,
    pub project_chat_turns: std::collections::BTreeMap<String, u64>,
    pub accounts: Vec<Account>,
    pub refresh_failed: Option<Source>,
}
