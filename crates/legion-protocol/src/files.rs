use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum FileOp {
    List {
        #[serde(default)]
        path: String,
        after: Option<String>,
    },
    Read {
        path: String,
    },
    Save {
        path: String,
        revision: String,
        text: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub directory: bool,
}
