//! Interactive user PTYs. Bytes are base64 so escape sequences and split
//! Unicode code points pass through the JSON transport unchanged.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CHUNK: usize = 8192;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum TerminalOp {
    Open {
        shell: Option<String>,
        rows: u16,
        cols: u16,
    },
    Read {
        id: Uuid,
    },
    Write {
        id: Uuid,
        bytes: String,
    },
    Resize {
        id: Uuid,
        rows: u16,
        cols: u16,
    },
    Interrupt {
        id: Uuid,
    },
    Processes {
        id: Uuid,
    },
    StopJob {
        id: Uuid,
        group: u32,
    },
    Close {
        id: Uuid,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    pub group: u32,
    pub foreground: bool,
}
