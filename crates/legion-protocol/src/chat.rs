//! D-018. Each page is a single bounded record. No provider credentials or executable tools.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Only the client reads files. The host receives a bounded snapshot, never a request to open a path.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    pub path: String,
    pub text: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnContext {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected: Vec<Uuid>,
    /// Explicit, bounded project recall. Never inferred from the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recall: Option<String>,
    #[serde(default)]
    pub attachments: Vec<String>,
    #[serde(default)]
    pub files: Vec<Attachment>,
    pub confirmation: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChatOp {
    Create {
        title: String,
        from: Option<Uuid>,
    },
    Next {
        after: Option<Uuid>,
        archived: bool,
    },
    Info {
        thread: Uuid,
    },
    Event {
        thread: Uuid,
        after: i64,
    },
    Draft {
        thread: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<Uuid>,
        text: String,
        attachments: Vec<String>,
    },
    SendProvider {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        draft_revision: Option<Uuid>,
        thread: Uuid,
        key: Uuid,
        target: Target,
        text: Option<String>,
        history: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        preview: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<TurnContext>,
    },
    SendLocal {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        draft_revision: Option<Uuid>,
        thread: Uuid,
        key: Uuid,
        text: Option<String>,
    },
    Cancel {
        thread: Uuid,
        key: Uuid,
    },
    Archive {
        thread: Uuid,
        archived: bool,
    },
    Compact {
        thread: Uuid,
        summary: String,
    },
    Clear {
        thread: Uuid,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Claude,
    Opencode,
    Codex,
    Api,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub provider: Provider,
    pub model: String,
    pub effort: Option<String>,
}
impl Provider {
    pub fn adapter_id(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Opencode => "opencode",
        }
    }
}
impl Target {
    pub fn label(&self) -> Result<String, crate::ErrorCode> {
        use crate::providers::{BUILTIN, Role};
        BUILTIN
            .require(self.provider.adapter_id(), Role::Chat)?
            .check_chat(self.effort.as_deref())?;
        crate::providers::validate_model(self.provider.adapter_id(), Role::Chat, &self.model)?;
        let prefix = match self.provider {
            Provider::Api => "api/",
            Provider::Claude => "claude/",
            Provider::Codex => "codex/",
            Provider::Opencode => "",
        };
        let suffix = self
            .effort
            .as_ref()
            .map(|e| format!("#{e}"))
            .unwrap_or_default();
        Ok(format!("{prefix}{}{suffix}", self.model))
    }
}
