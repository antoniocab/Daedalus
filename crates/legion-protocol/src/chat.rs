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
