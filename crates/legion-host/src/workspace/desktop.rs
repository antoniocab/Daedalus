//! The host authorizes a relative target. Only a local client can dispatch it.
use super::{
    Workspace, failure,
    files::{Root, valid},
};
use anyhow::{Result, ensure};
use legion_computer_use::Simulation;
use legion_protocol::{
    ErrorCode::{self, *},
    Reply,
    capabilities::DesktopCapability,
    desktop::DesktopOp,
};
use rustix::fs::{AtFlags, FileType, statat};
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct Session {
    dispatched: bool,
    simulation: Option<(Uuid, Simulation)>,
}
impl Session {
    pub fn handle(
        &mut self,
        workspace: &Workspace,
        root: &Root,
        project: Uuid,
        op: DesktopOp,
    ) -> Reply {
        use DesktopOp::*;
        let result = (|| -> Result<Reply> {
            let capability = op.capability();
            workspace.authorized_root(root, project)?;
            match op {
                OpenExternal { path } | Reveal { path } => {
                    ensure!(!self.dispatched, PermissionDenied);
                    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
                    ensure!(
                        !path.starts_with('/') && !parent.ends_with('/') && valid(name),
                        InvalidRequest
                    );
                    let dir = root.directory(parent)?;
                    let meta = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
                    let kind = FileType::from_raw_mode(meta.st_mode);
                    ensure!(
                        (kind == FileType::RegularFile && meta.st_nlink == 1)
                            || (kind == FileType::Directory
                                && capability == DesktopCapability::Reveal),
                        PermissionDenied
                    );
                    if capability == DesktopCapability::OpenExternal {
                        ensure!(meta.st_mode & 0o111 == 0, PermissionDenied);
                        if let Some((_, ext)) = name.rsplit_once('.') {
                            ensure!(
                                matches!(
                                    ext.to_ascii_lowercase().as_str(),
                                    "txt"
                                        | "md"
                                        | "rs"
                                        | "toml"
                                        | "json"
                                        | "yaml"
                                        | "yml"
                                        | "lock"
                                        | "log"
                                        | "csv"
                                        | "pdf"
                                        | "png"
                                        | "jpeg"
                                        | "jpg"
                                        | "webp"
                                        | "gif"
                                        | "py"
                                        | "js"
                                        | "ts"
                                        | "tsx"
                                        | "jsx"
                                        | "go"
                                        | "css"
                                        | "swift"
                                        | "c"
                                        | "h"
                                        | "cpp"
                                        | "java"
                                        | "xml"
                                        | "sql"
                                        | "ini"
                                        | "conf"
                                ),
                                PermissionDenied
                            );
                        }
                    }
                    self.dispatched = true;
                    Ok(Reply::DesktopTarget {
                        project,
                        capability,
                        path,
                        device: meta.st_dev as u64,
                        inode: meta.st_ino,
                    })
                }
                // Static tickets (including simulation) never authorize a native probe.
                ClockFormat { .. } | TestClock { .. } | AgentClock { .. } | ObserveClock { .. } => {
                    Ok(Reply::error(PermissionDenied))
                }
                Request {
                    scenario,
                    limit,
                    seconds,
                } => {
                    ensure!(self.simulation.is_none(), PermissionDenied);
                    let sim = Simulation::request(scenario, limit, seconds)?;
                    let report = sim.report();
                    self.simulation = Some((project, sim));
                    Ok(Reply::SimulatedDesktop { project, report })
                }
                Control { id, command } => {
                    let (owner, sim) = self.simulation.as_mut().ok_or(NotActive)?;
                    ensure!(project == *owner, PermissionDenied);
                    Ok(Reply::SimulatedDesktop {
                        project,
                        report: sim.control(id, command)?,
                    })
                }
            }
        })();
        result.unwrap_or_else(|e| {
            if e.is::<ErrorCode>() {
                failure(e)
            } else {
                Reply::error(InvalidRequest)
            }
        })
    }
}
