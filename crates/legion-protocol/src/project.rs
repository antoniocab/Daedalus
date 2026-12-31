use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryOp {
    Notebook {
        thread: Option<uuid::Uuid>,
    },
    Decide {
        thread: uuid::Uuid,
        source: String,
        relation: String,
        target: String,
        pending: bool,
    },
    Revise {
        decision: Decision,
    },
    DeleteThread {
        thread: uuid::Uuid,
        confirmation: String,
        keep: Vec<i64>,
    },
    Remember {
        source: String,
        relation: String,
        target: String,
    },
    Forget {
        id: i64,
    },
    Recall {
        query: String,
        hops: u8,
        limit: u8,
        bytes: u16,
    },
    Evidence {
        goal: i64,
        origin: String,
        depth: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum SettingsOp {
    Get,
    SetMode { value: Mode },
    SetEffort { value: Policy },
    CompareEffort { expected: Policy, value: Policy },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase", deny_unknown_fields)]
pub enum Mode {
    Direct {
        agent: Agent,
        native: Option<NativeRoles>,
    },
    Team {
        team: Team,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    DeepSeek,
    Claude,
    Codex,
    Antigravity,
    OpenCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Team {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_worker: Option<String>,
    pub coordinator: String,
    pub role: Role,
    pub workers: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    CoordinateOnly,
    Participate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeRoles {
    pub model: String,
    pub executor: Option<String>,
    pub role: Role,
    pub effort: Option<Effort>,
    pub executor_effort: Option<Effort>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub automatic: bool,
    pub levels: [Option<Effort>; 3],
    pub executor_levels: Option<[Option<Effort>; 3]>,
    pub manual: Levels,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levels {
    pub effort: Option<Effort>,
    pub executor_effort: Option<Effort>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub id: i64,
    pub source: String,
    pub relation: String,
    pub target: String,
    pub created: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub source: String,
    pub relation: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: i64,
    pub source: String,
    pub relation: String,
    pub target: String,
    pub pending: bool,
    pub pinned: bool,
    pub excluded: bool,
    pub shared: bool,
    pub goal: Option<i64>,
    pub state: String,
}
