use super::*;
use crate::workspace::{desktop, files::Root, git, terminal};
use legion_protocol::{
    session::{Grant, Permission},
    terminal::TerminalOp,
};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

const TTL: Duration = Duration::from_secs(60);
struct Lease {
    project: Uuid,
    permission: Permission,
    root: Root,
    until: Instant,
}

/// Lives on one connection. No grant is copied into the base capabilities.
#[derive(Default)]
pub(super) struct Control {
    lease: Option<Lease>,
    pub background: Arc<AtomicBool>,
    snapshot: Option<git::Snapshot>,
    desktop: desktop::Session,
    clock_turn: Option<(Uuid, Uuid, Uuid, Instant)>,
    terminals: std::collections::HashMap<Uuid, terminal::Session>,
}
impl Control {
    fn expire(&mut self, now: Instant) {
        if self.lease.as_ref().is_some_and(|l| l.until <= now) {
            self.clear_lease();
        }
    }
    fn clear_lease(&mut self) {
        self.lease = None;
        self.snapshot = None;
        self.desktop = desktop::Session::default();
    }
    fn status(&self, base: &Capabilities) -> Reply {
        Reply::SessionStatus {
            granted: base.clone(),
            requestable: Permission::ALL
                .iter()
                .copied()
                .filter(|p| p.available(base))
                .collect(),
            background: self.background.load(Ordering::Acquire),
            active: self.lease.as_ref().map(|l| Grant {
                project: l.project,
                permission: l.permission,
                actions: l
                    .permission
                    .actions()
                    .iter()
                    .copied()
                    .map(String::from)
                    .collect(),
                single_use: l.permission.single_use(),
                remaining_ms: l
                    .until
                    .saturating_duration_since(Instant::now())
                    .as_millis() as u64,
            }),
        }
    }
    pub fn handle(
        &mut self,
        cmd: &Command,
        base: &Capabilities,
        ws: &Workspace,
        profile: &Path,
    ) -> Option<Reply> {
        self.expire(Instant::now());
        let manager = base.engine.contains(&EngineCapability::SessionControl);
        match cmd {
            Command::SessionStatus {} => {
                if !base.engine.contains(&EngineCapability::Workspace) {
                    return Some(Reply::error(ErrorCode::PermissionDenied));
                }
                if let Some(lease) = &self.lease
                    && ws.authorized_root(&lease.root, lease.project).is_err()
                {
                    self.terminals.remove(&lease.project);
                    self.clear_lease();
                }
            }
            Command::RequestPermission { .. }
            | Command::ReleasePermission {}
            | Command::RevokePermission {}
            | Command::Background { .. }
                if !manager =>
            {
                return Some(Reply::error(ErrorCode::PermissionDenied));
            }
            Command::RequestPermission {
                project,
                permission,
            } => {
                self.clear_lease();
                if !permission.available(base) {
                    return Some(Reply::error(ErrorCode::PermissionDenied));
                }
                let root = match ws.pin(*project, profile) {
                    Ok(root) => root,
                    Err(e) => {
                        return Some(Reply::error(
                            e.downcast_ref::<ErrorCode>()
                                .copied()
                                .unwrap_or(ErrorCode::PermissionDenied),
                        ));
                    }
                };
                self.lease = Some(Lease {
                    project: *project,
                    permission: *permission,
                    root,
                    until: Instant::now() + TTL,
                });
            }
            Command::ReleasePermission {} => self.clear_lease(),
            Command::RevokePermission {} => {
                self.clock_turn = None;
                self.clear_lease();
                self.terminals.clear();
            }
            Command::Background { enabled } => self.background.store(*enabled, Ordering::Release),
            _ => return None,
        }
        Some(self.status(base))
    }

    /// Reading a goal never renews or consumes the grant.
    pub fn current(&mut self, project: Uuid, ws: &Workspace) -> Option<Permission> {
        self.expire(Instant::now());
        let lease = self.lease.as_ref().filter(|l| l.project == project)?;
        if ws.authorized_root(&lease.root, project).is_err() {
            self.terminals.remove(&project);
            self.clear_lease();
            return None;
        }
        Some(lease.permission)
    }
    // Identity loss closes the terminal. Expiry during the catalog lookup
    // parks it, just as expiry before the lookup does.
    fn after_validation(&mut self, project: Uuid, valid: bool, now: Instant) -> Option<Lease> {
        if !valid {
            self.terminals.remove(&project);
            self.clear_lease();
            return None;
        }
        self.expire(now);
        self.lease.take()
    }

    pub fn execute(
        &mut self,
        cmd: Command,
        ws: &Arc<Workspace>,
        project: Uuid,
        needed: Permission,
    ) -> Reply {
        let denied = || Reply::error(ErrorCode::PermissionDenied);
        self.expire(Instant::now());
        let Some(lease) = self.lease.as_ref() else {
            return denied();
        };
        // A Git read grant can preview a change, never confirm one.
        let preview = matches!(cmd, Command::GitChange { confirm: None, .. });
        if lease.project != project
            || (lease.permission != needed && !(preview && lease.permission == Permission::Git))
        {
            return denied();
        }
        let valid = ws.authorized_root(&lease.root, project).is_ok();
        let Some(lease) = self.after_validation(project, valid, Instant::now()) else {
            return denied();
        };
        let closing = matches!(
            cmd,
            Command::Terminal {
                operation: TerminalOp::Close { .. },
                ..
            }
        );
        let root = &lease.root;
        let result = match cmd {
            Command::Cycle { operation, .. } => ws.cycle(project, operation, |p| p == needed),
            Command::GitChange {
                change, confirm, ..
            } => {
                self.snapshot = None;
                ws.git_change(root, project, change, confirm)
            }
            Command::Git { operation, .. } => ws.git(root, project, operation, &mut self.snapshot),
            Command::Files { operation, .. } => {
                ws.files(root, project, operation, needed == Permission::FileWrite)
            }
            Command::Chat { operation, .. } => {
                let clock = matches!(&operation, legion_protocol::chat::ChatOp::SendProvider { text:Some(text), .. } if text.starts_with("/computer "));
                let reply = ws.chat(project, operation);
                self.clock_turn = match &reply {
                    Reply::ChatAccepted {
                        thread,
                        key,
                        duplicate: false,
                        ..
                    } if clock => Some((project, *thread, *key, Instant::now() + TTL)),
                    _ => None,
                };
                reply
            }
            Command::Desktop {
                operation: legion_protocol::desktop::DesktopOp::AgentClock { thread, key, nonce },
                ..
            } => {
                if let Some((p, t, k, until)) = self.clock_turn.take()
                    && (p, t, k) == (project, thread, key)
                    && !nonce.is_nil()
                    && Instant::now() < until
                    && ws.proposed_clock(project, thread, key).unwrap_or(false)
                    && Instant::now() < until.min(lease.until)
                {
                    Reply::ClockObservationGranted { project, nonce }
                } else {
                    denied()
                }
            }
            Command::Usage { refresh, .. } => ws.usage(root, project, refresh),
            Command::Instances { operation, .. } => ws.instances(root, project, operation),
            Command::Desktop {
                operation: legion_protocol::desktop::DesktopOp::ClockFormat { nonce, mode },
                ..
            } if !nonce.is_nil() => Reply::ClockFormatGranted {
                project,
                nonce,
                mode,
            },
            Command::Desktop {
                operation: legion_protocol::desktop::DesktopOp::TestClock { nonce },
                ..
            } if needed == Permission::TestClock && !nonce.is_nil() => {
                Reply::ClockTestGranted { project, nonce }
            }
            Command::Desktop {
                operation: legion_protocol::desktop::DesktopOp::ObserveClock { nonce },
                ..
            } if needed == Permission::ObserveClock && !nonce.is_nil() => {
                Reply::ClockObservationGranted { project, nonce }
            }
            Command::Desktop { operation, .. } => self.desktop.handle(ws, root, project, operation),
            Command::Terminal { operation, .. } => self.terminal(ws, root, project, operation),
            _ => return denied(),
        };
        // The use is spent even on a failed or uncertain mutation.
        let closed = closing && matches!(result, Reply::TerminalAck { .. });
        if preview || (!lease.permission.single_use() && !closed) {
            self.lease = Some(lease);
        }
        result
    }

    // One PTY per project and controller. A tab can be parked, but using it
    // again requires the matching live lease. Revocation closes every PTY.
    fn terminal(
        &mut self,
        ws: &Workspace,
        root: &Root,
        project: Uuid,
        operation: TerminalOp,
    ) -> Reply {
        const MAX_TERMINALS: usize = 8;
        if matches!(operation, TerminalOp::Open { .. }) {
            if self.terminals.contains_key(&project) || self.terminals.len() >= MAX_TERMINALS {
                return Reply::error(ErrorCode::PermissionDenied);
            }
            let mut session = terminal::Session::default();
            let reply = session.handle(ws, root, project, operation);
            if matches!(reply, Reply::TerminalOpened { .. }) {
                self.terminals.insert(project, session);
            }
            return reply;
        }
        let Some(session) = self.terminals.get_mut(&project) else {
            return Reply::error(ErrorCode::NotActive);
        };
        let closing = matches!(operation, TerminalOp::Close { .. });
        let reply = session.handle(ws, root, project, operation);
        if closing && matches!(reply, Reply::TerminalAck { .. }) {
            self.terminals.remove(&project);
        }
        reply
    }
}

#[test]
fn expiry_is_monotonic_and_never_extends_on_status() {
    let profile = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = Root::open(dir.path(), profile.path(), &profile.path().join("db")).unwrap();
    let now = Instant::now();
    let mut c = Control {
        lease: Some(Lease {
            project: Uuid::new_v4(),
            permission: Permission::Publish,
            root,
            until: now + TTL,
        }),
        ..Default::default()
    };
    c.expire(now);
    let _ = c.status(&Capabilities::default());
    let project = c.lease.as_ref().unwrap().project;
    c.terminals.insert(project, terminal::Session::default());
    assert!(c.after_validation(project, true, now + TTL).is_none());
    assert!(c.lease.is_none());
    assert!(c.terminals.contains_key(&project));
    assert!(c.after_validation(project, false, now + TTL).is_none());
    assert!(!c.terminals.contains_key(&project));
}
