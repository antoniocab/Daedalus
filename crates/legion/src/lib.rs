//! Motor local de Daedalus. Las decisiones de ejecución pertenecen a Legion.
#![forbid(unsafe_code)]

pub mod adaptive;
mod atomic;
pub mod cycle;
pub mod delegation;
pub mod effort;
mod pair;
pub mod patch;
pub mod quota;
mod store;
pub mod subtasks;
pub use store::chat;
pub use store::{
    Binding, CycleCharge, CycleError, Event, Fact, Goal, GoalError, GoalStatus, LinkStatus,
    MemoryInput, ProjectData, ProjectDecision, ProjectIdentityConflict, ProjectLink, State, Store,
    Transition, Wait,
};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Edge {
    pub source: String,
    pub relation: String,
    pub target: String,
}

impl Edge {
    pub fn new(source: &str, relation: &str, target: &str) -> Self {
        Self {
            source: source.into(),
            relation: relation.into(),
            target: target.into(),
        }
    }
}

/// A worker proposes text. It never needs a database handle or shell access.
pub trait TextWorker {
    fn id(&self) -> &str;
    fn propose(&self, objective: &str, source: &str) -> Result<String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    CoordinateOnly,
    Participate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_worker: Option<String>,
    pub coordinator: String,
    pub role: Role,
    pub workers: Vec<String>,
}

impl Team {
    fn profile(id: &str) -> String {
        id.trim().to_ascii_lowercase()
    }

    pub fn preferred(&self) -> Option<String> {
        self.default_worker.as_deref().map(Self::profile)
    }

    pub fn normalized(mut self) -> Self {
        self.coordinator = Self::profile(&self.coordinator);
        self.default_worker = self.preferred();
        for worker in &mut self.workers {
            *worker = Self::profile(worker);
        }
        self
    }

    /// Input IDs identify connection profiles, not vendor or model names.
    pub fn eligible(&self) -> Result<Vec<String>> {
        let coordinator = Self::profile(&self.coordinator);
        ensure!(!coordinator.is_empty(), "Falta el coordinador");
        let mut ids = Vec::new();
        for worker in &self.workers {
            let id = Self::profile(worker);
            ensure!(!id.is_empty(), "Perfil de ejecución vacío");
            if id != coordinator && !ids.contains(&id) {
                ids.push(id);
            }
        }
        if self.role == Role::Participate {
            ids.push(coordinator);
        }
        if let Some(worker) = self.preferred() {
            ensure!(
                ids.contains(&worker),
                "El ejecutor predeterminado debe pertenecer al equipo y tener permiso para participar"
            );
        }
        Ok(ids)
    }
}

/// Only the direct launcher needs to know which executable to start.
/// Team profiles remain independent of this list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    DeepSeek,
    Codex,
    Claude,
    Antigravity,
    OpenCode,
}

impl Agent {
    pub fn adapter_id(self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity",
            Self::DeepSeek => "deepseek",
            _ => self.executable(),
        }
    }
    pub fn executable(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Antigravity => "agy",
            Self::DeepSeek => "dsh",
            Self::OpenCode => "opencode",
        }
    }
}

impl std::str::FromStr for Agent {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "deepseek" | "dsh" => Ok(Self::DeepSeek),
            "codex" => Ok(Self::Codex),
            "claude" | "claude-code" => Ok(Self::Claude),
            "antigravity" | "agy" => Ok(Self::Antigravity),
            "opencode" => Ok(Self::OpenCode),
            _ => Err("Elige codex, claude, deepseek, antigravity u opencode".into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum Mode {
    Direct {
        agent: Agent,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native: Option<NativeRoles>,
    },
    Team {
        team: Team,
    },
}

impl Mode {
    pub fn direct_agent(&self) -> Result<Agent> {
        match self {
            Self::Direct { agent, .. } => Ok(*agent),
            Self::Team { .. } => anyhow::bail!(
                "El chat interactivo requiere el modo directo. Usa mode direct <agente>"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeRoles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor_effort: Option<Effort>,
    pub model: String,
    pub executor: Option<String>,
    pub role: Role,
}
impl NativeRoles {
    pub fn validate_models(&self) -> Result<()> {
        for id in std::iter::once(&self.model).chain(&self.executor) {
            ensure!(
                !id.is_empty()
                    && id.len() <= 128
                    && id.as_bytes()[0].is_ascii_alphanumeric()
                    && id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_')),
                "Identificador de modelo no válido"
            );
        }
        Ok(())
    }
}
impl Mode {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Team { team } => {
                team.eligible()?;
            }
            Self::Direct {
                agent,
                native: Some(roles),
            } => {
                ensure!(
                    *agent == Agent::Claude,
                    "Los modelos internos solo están disponibles en Claude Code"
                );
                ensure!(
                    roles.executor.is_some() || roles.executor_effort.is_none(),
                    "El esfuerzo del ejecutor necesita un ejecutor"
                );
                roles.validate_models()?;
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }
}
impl std::str::FromStr for Effort {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        [Self::Low, Self::Medium, Self::High, Self::Xhigh, Self::Max]
            .into_iter()
            .find(|e| e.name() == s)
            .ok_or_else(|| "Elige low, medium, high, xhigh o max".into())
    }
}
pub mod local;
