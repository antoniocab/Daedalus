//! D-019.1. Adapter support is neither a session grant nor a model availability probe.
//! Profiles are supplied by Legion. Never accept a capability declaration from a prompt.
use crate::ErrorCode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    Pending,
    LauncherOnly,
    Local,
    SimulatedCli,
    CompatibleApi,
    VerifiedProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    Unavailable,
    Message,
    TextBlock,
    TextDelta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tools {
    None,
    NativeDelegation,
    Legion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Usage {
    Unknown,
    NotMetered,
    Estimated,
    Reported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatEffort {
    Low,
    Medium,
    High,
}
impl ChatEffort {
    fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Direct,
    Chat,
    CycleCoordinator,
    Executor,
    Reviewer,
    ToolCoordinator,
}

/// Capabilities exposed through Legion. Execution means proposing edits, never applying them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub evidence: Evidence,
    pub direct: bool,
    pub delivery: Delivery,
    pub chat_efforts: Vec<ChatEffort>,
    pub resume_from_log: bool,
    pub cancel_turn: bool,
    pub tools: Tools,
    pub assign: bool,
    pub propose_edits: bool,
    pub review: bool,
    pub usage: Usage,
}

impl Profile {
    pub fn supports(&self, role: Role) -> bool {
        if self.evidence == Evidence::Pending {
            return false;
        }
        if role != Role::Direct && self.evidence == Evidence::LauncherOnly {
            return false;
        }
        match role {
            Role::Direct => self.direct,
            Role::Chat => {
                self.delivery != Delivery::Unavailable && self.resume_from_log && self.cancel_turn
            }
            Role::CycleCoordinator => self.assign && self.review,
            Role::Executor => self.propose_edits,
            Role::Reviewer => self.review,
            // A fixed cycle or a native subagent is not a general Legion tool loop.
            Role::ToolCoordinator => {
                self.assign
                    && self.tools == Tools::Legion
                    && matches!(self.evidence, Evidence::VerifiedProfile | Evidence::Local)
            }
        }
    }

    pub fn check_chat(&self, effort: Option<&str>) -> Result<(), ErrorCode> {
        if !self.supports(Role::Chat) {
            return Err(ErrorCode::UnsupportedRole);
        }
        if let Some(level) = effort
            && !self.chat_efforts.iter().any(|e| e.name() == level)
        {
            return Err(ErrorCode::InvalidRequest);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Schema {
    #[serde(rename = "v1")]
    V1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: Schema,
    pub profiles: BTreeMap<String, Profile>,
}
impl Catalog {
    pub fn check_cycle(&self, coordinator: &str, worker: &str) -> Result<(), ErrorCode> {
        self.require(coordinator, Role::CycleCoordinator)?;
        self.require(worker, Role::Executor)?;
        Ok(())
    }

    pub fn require(&self, id: &str, role: Role) -> Result<&Profile, ErrorCode> {
        self.profiles
            .get(id)
            .ok_or(ErrorCode::UnknownProvider)
            .and_then(|p| {
                if p.supports(role) {
                    Ok(p)
                } else {
                    Err(ErrorCode::UnsupportedRole)
                }
            })
    }
}

/// Declared local contract only. No path, profile secrets, subprocess or quota checks.
pub static BUILTIN: LazyLock<Catalog> = LazyLock::new(|| {
    use ChatEffort::*;
    let pending = Profile {
        evidence: Evidence::Pending,
        direct: false,
        delivery: Delivery::Unavailable,
        chat_efforts: vec![],
        resume_from_log: false,
        cancel_turn: false,
        tools: Tools::None,
        assign: false,
        propose_edits: false,
        review: false,
        usage: Usage::Unknown,
    };
    let cabra = Profile {
        evidence: Evidence::Local,
        delivery: Delivery::TextBlock,
        resume_from_log: true,
        cancel_turn: true,
        usage: Usage::NotMetered,
        ..pending.clone()
    };
    let cli = Profile {
        evidence: Evidence::SimulatedCli,
        direct: true,
        chat_efforts: vec![Low, Medium, High],
        // Capability only. Actual readings require a source and an explicit grant.
        usage: Usage::Reported,
        ..cabra.clone()
    };
    let profiles = BTreeMap::from([
        ("cabra".into(), cabra),
        (
            "claude".into(),
            Profile {
                delivery: Delivery::TextDelta,
                tools: Tools::NativeDelegation,
                assign: true,
                propose_edits: true,
                review: true,
                ..cli.clone()
            },
        ),
        (
            "opencode".into(),
            Profile {
                propose_edits: true,
                assign: true,
                review: true,
                ..cli.clone()
            },
        ),
        (
            "codex".into(),
            Profile {
                assign: true,
                review: true,
                delivery: Delivery::Message,
                propose_edits: true,
                ..cli
            },
        ),
        (
            "antigravity".into(),
            Profile {
                evidence: Evidence::LauncherOnly,
                direct: true,
                ..pending.clone()
            },
        ),
        (
            "deepseek".into(),
            Profile {
                evidence: Evidence::LauncherOnly,
                direct: true,
                ..pending.clone()
            },
        ),
        (
            "api".into(),
            Profile {
                evidence: Evidence::CompatibleApi,
                delivery: Delivery::Message,
                assign: true,
                review: true,
                propose_edits: true,
                resume_from_log: true,
                cancel_turn: true,
                ..pending.clone()
            },
        ),
        ("ollama".into(), pending),
    ]);
    Catalog {
        schema: Schema::V1,
        profiles,
    }
});

/// Passive inspection in the process that would launch the adapter.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    pub adapter: String,
    pub role: Role,
    pub model: Option<String>,
    pub effort: Option<String>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Runtime {
    Builtin,
    Configured,
    Located,
    Missing,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelStatus {
    NotRequested,
    Unverified,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Availability {
    pub runtime: Runtime,
    pub model: ModelStatus,
}

pub fn validate_model(adapter: &str, role: Role, model: &str) -> Result<(), ErrorCode> {
    let id = match adapter {
        "opencode" => model
            .strip_prefix("opencode/")
            .or_else(|| model.strip_prefix("opencode-go/"))
            .ok_or(ErrorCode::InvalidRequest)?,
        "codex" | "claude" | "api" => model,
        _ => return Err(ErrorCode::InvalidRequest),
    };
    let max = if role == Role::Chat || adapter == "opencode" {
        127
    } else {
        128
    };
    if model.len() > max
        || !id.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !id.bytes().all(|c| {
            c.is_ascii_alphanumeric()
                || b"._-".contains(&c)
                || (adapter == "api" && b"/:".contains(&c))
        })
    {
        return Err(ErrorCode::InvalidRequest);
    }
    Ok(())
}
