//! Project-scoped instance bindings. Only the host chooses a profile.
use crate::providers::{Availability, Probe};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Register {
        alias: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        current_account: bool,
        target: Probe,
        config_profile: Option<String>,
        thread: Option<Uuid>,
    },
    List,
    /// Confirm an interrupted call has stopped. Retain its full estimated debit.
    Reconcile {
        id: Uuid,
        reservation: Uuid,
    },
    Remove {
        id: Uuid,
    },
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: Uuid,
    pub alias: String,
    pub profile: Uuid,
    #[serde(default)]
    pub default_profile: bool,
    #[serde(default)]
    pub account_bound: bool,
    pub config_profile: Option<String>,
    pub thread: Option<Uuid>,
    pub target: Option<Probe>,
    pub availability: Option<Availability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<crate::ErrorCode>,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reservation: Option<Uuid>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    Unavailable,
    Incompatible,
    Detached,
    Reserved,
    Uncertain,
}
