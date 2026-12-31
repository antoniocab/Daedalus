//! Local client actions and a closed set of simulated clock scenarios.
//! No commands, credentials, screenshots or arbitrary UI inputs on this wire.
use crate::capabilities::DesktopCapability;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum DesktopOp {
    OpenExternal {
        path: String,
    },
    Reveal {
        path: String,
    },
    ClockFormat {
        nonce: Uuid,
        mode: ClockAdjustment,
    },
    TestClock {
        nonce: Uuid,
    },
    AgentClock {
        thread: Uuid,
        key: Uuid,
        nonce: Uuid,
    },
    ObserveClock {
        nonce: Uuid,
    },
    Request {
        scenario: Scenario,
        limit: u8,
        seconds: u16,
    },
    Control {
        id: Uuid,
        command: Control,
    },
}
impl DesktopOp {
    pub fn capability(&self) -> DesktopCapability {
        match self {
            Self::OpenExternal { .. } => DesktopCapability::OpenExternal,
            Self::Reveal { .. } => DesktopCapability::Reveal,
            _ => DesktopCapability::ComputerUse,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    BrokenClock,
    Clock,
    Temporary24h,
    LostFocus,
    Credentials,
    Unreadable,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    Allow,
    Deny,
    Next,
    Pause,
    Resume,
    Stop,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Pending,
    Active,
    Paused,
    Denied,
    Stopped,
    Expired,
    Exhausted,
    LostFocus,
    NeedsUser,
    Unverified,
    Passed,
    Failed,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    LaunchClock,
    Enter65,
    Convert,
    Inspect,
    ReadFormat,
    Set24h,
    Reopen,
    Restore,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub id: Uuid,
    pub scenario: Scenario,
    pub state: State,
    pub limit: u8,
    pub seconds: u16,
    pub steps: Vec<Step>,
    pub expected: String,
    pub observed: Option<String>,
    pub restore_pending: bool,
}

/// Closed proposal. The response cannot carry arguments, permissions or code.
pub const CLOCK_PROPOSAL: &str = "LEGION_OBSERVE_CLOCK";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClockAdjustment {
    Temporary,
    Restore,
    Keep12,
    Keep24,
}
