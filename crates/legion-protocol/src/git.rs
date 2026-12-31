//! Typed Git operations. Clients cannot supply Git flags or revision expressions.
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum GitOp {
    Status {
        cursor: Option<Cursor>,
    },
    Diff {
        path: String,
        side: Side,
        cursor: Option<Cursor>,
    },
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Staged,
    Worktree,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub offset: usize,
    pub revision: String,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Change {
    pub path: String,
    pub original: Option<String>,
    pub staged: Option<Kind>,
    pub worktree: Option<Kind>,
}
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Untracked,
    Conflict,
}

use crate::capabilities::{Capabilities, EngineCapability as Cap};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Mutation {
    Stage { path: String },
    Discard { path: String },
    Unstage { path: String },
    Commit { message: String },
    Publish,
}
#[derive(Clone, Copy)]
pub enum MutationKind {
    Stage,
    Discard,
    Unstage,
    Commit,
    Publish,
}

impl Mutation {
    pub fn kind(&self) -> MutationKind {
        match self {
            Self::Stage { .. } => MutationKind::Stage,
            Self::Discard { .. } => MutationKind::Discard,
            Self::Unstage { .. } => MutationKind::Unstage,
            Self::Commit { .. } => MutationKind::Commit,
            Self::Publish => MutationKind::Publish,
        }
    }
}

impl MutationKind {
    pub fn request(self, c: &mut Capabilities) {
        match self {
            Self::Stage => {
                c.engine.insert(Cap::GitStage);
            }
            Self::Discard => {
                c.engine.insert(Cap::GitDiscard);
            }
            Self::Unstage => {
                c.engine.insert(Cap::GitUnstage);
            }
            Self::Commit => c.permissions.commit = true,
            Self::Publish => c.permissions.publish = true,
        }
    }
    pub fn allowed(self, c: &Capabilities) -> bool {
        match self {
            Self::Stage => c.engine.contains(&Cap::GitStage),
            Self::Discard => c.engine.contains(&Cap::GitDiscard),
            Self::Unstage => c.engine.contains(&Cap::GitUnstage),
            Self::Commit => c.permissions.commit,
            Self::Publish => c.permissions.publish,
        }
    }
    pub fn consume(self, c: &mut Capabilities) -> bool {
        match self {
            Self::Stage => c.engine.remove(&Cap::GitStage),
            Self::Discard => c.engine.remove(&Cap::GitDiscard),
            Self::Unstage => c.engine.remove(&Cap::GitUnstage),
            Self::Commit => std::mem::take(&mut c.permissions.commit),
            Self::Publish => std::mem::take(&mut c.permissions.publish),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Review {
    pub change: Mutation,
    pub branch: String,
    pub head: Option<String>,
    pub target: Option<String>,
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    pub index_digest: String,
    pub confirmation: String,
}
