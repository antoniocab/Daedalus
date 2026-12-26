//! Read-only operations. Clients cannot supply Git flags or revision expressions.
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
