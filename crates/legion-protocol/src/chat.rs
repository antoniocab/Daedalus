//! D-018. Each page is a single bounded record. No provider credentials or executable tools.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
        text: String,
        attachments: Vec<String>,
    },
    SendProvider {
        thread: Uuid,
        key: Uuid,
        target: Target,
        text: Option<String>,
        history: bool,
    },
    SendLocal {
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
        let invalid = crate::ErrorCode::InvalidRequest;
        let (prefix, id) = match self.provider {
            Provider::Claude => ("claude/", self.model.as_str()),
            Provider::Codex => ("codex/", self.model.as_str()),
            Provider::Opencode => (
                "",
                self.model
                    .strip_prefix("opencode/")
                    .or_else(|| self.model.strip_prefix("opencode-go/"))
                    .ok_or(invalid)?,
            ),
        };
        if self.model.len() > 127
            || id.is_empty()
            || !id.as_bytes()[0].is_ascii_alphanumeric()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return Err(invalid);
        }
        let suffix = self
            .effort
            .as_ref()
            .map(|e| format!("#{e}"))
            .unwrap_or_default();
        Ok(format!("{prefix}{}{suffix}", self.model))
    }
}
