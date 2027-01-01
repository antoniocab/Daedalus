#![forbid(unsafe_code)]
//! D-017. One bounded UTF-8 JSON object per line. No arbitrary shell commands.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Read, Write};
use uuid::Uuid;

pub mod capabilities;
pub mod chat;
pub mod cycle;
pub mod desktop;
mod error;
pub mod files;
pub mod git;
pub mod goal;
pub mod instances;
pub mod pages;
pub mod project;
pub mod providers;
pub mod session;
pub mod terminal;
pub mod usage;
use capabilities::Capabilities;
pub use error::ErrorCode;
pub const VERSION: u16 = 1;
pub const MAX_FRAME: usize = 16384;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u16,
    pub request: Uuid,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pages: bool,
    pub command: Command,
}
impl Request {
    pub fn new(command: Command) -> Self {
        Self {
            version: VERSION,
            request: Uuid::new_v4(),
            pages: false,
            command,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalAction {
    Pause,
    Resume,
    Cancel,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Hello,
    SessionStatus {},
    RequestPermission {
        project: Uuid,
        permission: session::Permission,
    },
    /// Drop the current grant while keeping user PTYs parked.
    ReleasePermission {},
    RevokePermission {},
    Background {
        enabled: bool,
    },
    GoalText {
        project: Uuid,
        goal: i64,
        uuid: Uuid,
        offset: usize,
    },
    GoalStatus {
        project: Uuid,
        goal: i64,
    },
    Providers {},
    Usage {
        project: Uuid,
        refresh: Option<usage::Source>,
    },
    Instances {
        project: Uuid,
        operation: instances::Operation,
    },
    ProviderCheck {
        query: providers::Probe,
    },
    Negotiate {
        requested: Capabilities,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proof: Option<Uuid>,
    },
    Desktop {
        project: Uuid,
        operation: desktop::DesktopOp,
    },
    Terminal {
        project: Uuid,
        operation: terminal::TerminalOp,
    },
    GitChange {
        project: Uuid,
        change: git::Mutation,
        confirm: Option<String>,
    },
    Git {
        project: Uuid,
        operation: git::GitOp,
    },
    Files {
        project: Uuid,
        operation: files::FileOp,
    },
    Memory {
        project: Uuid,
        operation: project::MemoryOp,
    },
    Settings {
        project: Uuid,
        operation: project::SettingsOp,
    },
    Cycle {
        project: Uuid,
        operation: cycle::CycleOp,
    },
    ProjectOpen {
        root: String,
    },
    ProjectNext {
        after: Option<Uuid>,
    },
    /// Preserve textual idempotency keys shared with the administrative CLI.
    GoalCreate {
        project: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<Uuid>,
        key: String,
        objective: String,
    },
    GoalAdd {
        project: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<Uuid>,
        key: Uuid,
        objective: String,
    },
    GoalNext {
        project: Uuid,
        after: i64,
    },
    GoalChange {
        project: Uuid,
        goal: i64,
        action: GoalAction,
    },
    GoalEvent {
        project: Uuid,
        goal: i64,
        after: i64,
    },
    Approve {
        project: Uuid,
        task: Uuid,
    },
    Apply {
        project: Uuid,
        task: Uuid,
    },
    Chat {
        project: Uuid,
        operation: chat::ChatOp,
    },
    /// Replay seq > after, then follow the active turn until caught up and idle.
    ChatWatch {
        project: Uuid,
        thread: Uuid,
        after: u64,
    },
    Start {
        project: Uuid,
        thread: Uuid,
        task: Uuid,
    },
    Watch {
        project: Uuid,
        task: Uuid,
        after: u64,
    },
    Cancel {
        project: Uuid,
        task: Uuid,
    },
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub version: u16,
    pub request: Option<Uuid>,
    pub result: Reply,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    SessionStatus {
        granted: Capabilities,
        active: Option<session::Grant>,
        #[serde(default)]
        requestable: Vec<session::Permission>,
        background: bool,
    },
    GoalStatus {
        project: Uuid,
        goal: i64,
        state: String,
        last_seq: i64,
        waiting: Option<session::WaitReason>,
        retry_at: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view: Option<Box<goal::View>>,
    },
    GoalText {
        project: Uuid,
        goal: i64,
        uuid: Uuid,
        offset: usize,
        chunk: String,
        next: Option<usize>,
    },
    Usage {
        project: Uuid,
        report: usage::Report,
    },
    /// The mutation is durable. Refresh with List only.
    InstancesCommitted {
        project: Uuid,
        refresh_error: ErrorCode,
    },
    Instances {
        project: Uuid,
        entries: Vec<instances::Entry>,
    },
    ClockFormatGranted {
        project: Uuid,
        nonce: Uuid,
        mode: desktop::ClockAdjustment,
    },
    ClockTestGranted {
        project: Uuid,
        nonce: Uuid,
    },
    ClockObservationGranted {
        project: Uuid,
        nonce: Uuid,
    },
    DesktopTarget {
        project: Uuid,
        capability: capabilities::DesktopCapability,
        path: String,
        device: u64,
        inode: u64,
    },
    SimulatedDesktop {
        project: Uuid,
        report: desktop::Report,
    },
    TerminalOpened {
        project: Uuid,
        id: Uuid,
        pid: u32,
        cwd: String,
        branch: Option<String>,
        shell: String,
    },
    TerminalData {
        project: Uuid,
        id: Uuid,
        bytes: String,
        exit: Option<u32>,
    },
    TerminalProcesses {
        project: Uuid,
        id: Uuid,
        processes: Vec<terminal::Process>,
        truncated: bool,
    },
    TerminalAck {
        project: Uuid,
        id: Uuid,
    },
    GitReview {
        project: Uuid,
        review: Box<git::Review>,
    },
    GitChanged {
        project: Uuid,
        head: Option<String>,
    },
    GitStatus {
        project: Uuid,
        branch: Option<String>,
        head: Option<String>,
        changes: Vec<git::Change>,
        next: Option<git::Cursor>,
    },
    GitDiff {
        project: Uuid,
        side: git::Side,
        binary: bool,
        patch: String,
        next: Option<git::Cursor>,
    },
    Directory {
        project: Uuid,
        entries: Vec<files::Entry>,
        more: bool,
    },
    Document {
        project: Uuid,
        text: String,
        revision: String,
    },
    FileSaved {
        project: Uuid,
        revision: String,
    },
    ProviderCheck {
        availability: providers::Availability,
    },
    Providers {
        catalog: providers::Catalog,
    },
    Ready {
        #[serde(default)]
        pages: bool,
        pid: u32,
        capabilities: Vec<String>,
        #[serde(default)]
        granted: Capabilities,
    },
    Project {
        project: Uuid,
        root: String,
    },
    Goal {
        project: Uuid,
        goal: i64,
        objective: String,
        truncated: bool,
        state: String,
        duplicate: bool,
    },
    GoalEvent {
        project: Uuid,
        goal: i64,
        seq: i64,
        created: String,
        state: String,
        detail: String,
        truncated: bool,
    },
    Notebook {
        request_key: Option<Uuid>,
        thread: Option<Uuid>,
        project: Uuid,
        decisions: Vec<project::Decision>,
        confirmation: String,
        active: bool,
        title: String,
    },
    Remembered {
        project: Uuid,
        id: i64,
    },
    Forgotten {
        project: Uuid,
        id: i64,
    },
    Facts {
        project: Uuid,
        facts: Vec<project::Fact>,
    },
    Evidence {
        project: Uuid,
        edges: Vec<project::Edge>,
        truncated: bool,
    },
    Settings {
        project: Uuid,
        mode: Option<project::Mode>,
        effort: project::Policy,
    },
    Saved {
        project: Uuid,
    },
    PatchRecovery {
        project: Uuid,
        goal: i64,
        outcome: String,
        confirmation: String,
    },
    CycleReview {
        project: Uuid,
        goal: i64,
        state: String,
        token: String,
        chunk: String,
        next: Option<usize>,
    },
    Accepted {
        duplicate: bool,
    },
    Event {
        project: Uuid,
        thread: Uuid,
        task: Uuid,
        seq: u64,
        time_ms: u64,
        state: String,
    },
    Thread {
        project: Uuid,
        thread: Uuid,
        title: String,
    },
    DraftSaved {
        project: Uuid,
        thread: Uuid,
        revision: Uuid,
    },
    ThreadInfo {
        /// Resume at a turn boundary, never in the middle of a stream.
        #[serde(default)]
        replay_after: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        active_request: Option<Uuid>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cycle_goal: Option<i64>,
        #[serde(default)]
        draft_revision: Uuid,
        project: Uuid,
        thread: Uuid,
        title: String,
        text: String,
        attachments: Vec<String>,
        last_seq: i64,
        archived: bool,
    },
    ChatPreview {
        project: Uuid,
        thread: Uuid,
        provider: String,
        prompt: String,
        confirmation: String,
    },
    ChatAccepted {
        project: Uuid,
        thread: Uuid,
        key: Uuid,
        seq: i64,
        duplicate: bool,
    },
    /// Transport heartbeat only. Never persist or advance the durable cursor.
    ChatPending {
        project: Uuid,
        thread: Uuid,
        after: u64,
    },
    ChatEvent {
        project: Uuid,
        thread: Uuid,
        seq: u64,
        created: String,
        body: serde_json::Value,
    },
    End,
    Error {
        code: ErrorCode,
    },
}
impl Reply {
    pub fn error(code: ErrorCode) -> Self {
        Self::Error { code }
    }
}
pub fn send(w: &mut impl Write, body: &impl Serialize) -> Result<()> {
    let mut frame = serde_json::to_vec(body)?;
    ensure!(frame.len() <= MAX_FRAME, "Mensaje demasiado largo");
    frame.push(b'\n');
    w.write_all(&frame)?;
    w.flush()?;
    Ok(())
}
pub fn line(r: &mut impl BufRead) -> Result<Option<Vec<u8>>> {
    let mut buf = Vec::new();
    if r.take(MAX_FRAME as u64 + 1).read_until(b'\n', &mut buf)? == 0 {
        return Ok(None);
    }
    ensure!(
        buf.pop() == Some(b'\n'),
        "Mensaje incompleto o demasiado largo"
    );
    Ok(Some(buf))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded() {
        assert!(line(&mut &vec![b'a'; MAX_FRAME + 2][..]).is_err());
        assert!(line(&mut &b"{}"[..]).is_err());
        assert_eq!(line(&mut &b"{}\n"[..]).unwrap().unwrap(), b"{}");
    }
}
