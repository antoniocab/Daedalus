use super::*;
use crate::workspace::files::Root;
use legion_protocol::{
    cycle::CycleOp,
    git::MutationKind,
    session::{Grant, Permission},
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
}
impl Control {
    fn expire(&mut self, now: Instant) {
        if self.lease.as_ref().is_some_and(|l| l.until <= now) {
            self.lease = None;
        }
    }
    fn status(&self, base: &Capabilities) -> Reply {
        Reply::SessionStatus {
            granted: base.clone(),
            background: self.background.load(Ordering::Acquire),
            active: self.lease.as_ref().map(|l| Grant {
                project: l.project,
                permission: l.permission,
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
            Command::SessionStatus {} => {}
            Command::RequestPermission { .. }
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
                self.lease = None;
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
            Command::RevokePermission {} => self.lease = None,
            Command::Background { enabled } => self.background.store(*enabled, Ordering::Release),
            _ => return None,
        }
        Some(self.status(base))
    }

    pub fn execute(&mut self, cmd: Command, ws: &Arc<Workspace>, base: &Capabilities) -> Reply {
        use Permission::*;
        let denied = || Reply::error(ErrorCode::PermissionDenied);
        let (project, needed, consume) = match &cmd {
            Command::Cycle {
                project,
                operation: CycleOp::Approve { .. },
            } => (*project, Approve, true),
            Command::Cycle {
                project,
                operation:
                    CycleOp::Apply { .. }
                    | CycleOp::Reconcile {
                        confirm: Some(_), ..
                    },
            } => (*project, Apply, true),
            Command::GitChange {
                project,
                change,
                confirm,
            } => {
                let permission = match change.kind() {
                    MutationKind::Commit => Commit,
                    MutationKind::Publish => Publish,
                    _ => return denied(),
                };
                (*project, permission, confirm.is_some())
            }
            _ => return denied(),
        };
        self.expire(Instant::now());
        let Some(lease) = self.lease.take() else {
            return denied();
        };
        if lease.project != project || lease.permission != needed {
            self.lease = Some(lease);
            return denied();
        }
        if ws.authorized_root(&lease.root, project).is_err() || Instant::now() >= lease.until {
            return denied();
        }
        let result = match cmd {
            Command::Cycle { operation, .. } => {
                let mut caps = base.clone();
                caps.engine.insert(EngineCapability::Decisions);
                caps.permissions.approve = needed == Approve;
                caps.permissions.apply = needed == Apply;
                ws.cycle(project, operation, &caps)
            }
            Command::GitChange {
                change, confirm, ..
            } => ws.git_change(&lease.root, project, change, confirm),
            _ => unreachable!(),
        };
        if !consume {
            self.lease = Some(lease);
        }
        result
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
    c.expire(now + TTL);
    assert!(c.lease.is_none());
}
