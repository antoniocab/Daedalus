//! A terminal belongs to exactly one negotiated connection. Its IO is never
//! submitted to the agent queue or stored in SQLite.
use super::{Workspace, failure, files::Root};
use anyhow::{Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use legion_protocol::{
    ErrorCode::{self, *},
    Reply,
    terminal::{CHUNK, Process, TerminalOp},
};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use rustix::process::{Pid, Signal, getpgid, getsid, kill_process_group};
use std::{
    io::{Read, Write},
    path::Path,
    process::Command,
    thread,
    time::Duration,
};
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct Session {
    used: bool,
    running: Option<Terminal>,
}

struct Terminal {
    project: Uuid,
    id: Uuid,
    leader: Pid,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    io: filedescriptor::FileDescriptor,
    pending: Vec<u8>,
    exit: Option<u32>,
}

fn size(rows: u16, cols: u16) -> Result<PtySize> {
    ensure!(
        (1..=1000).contains(&rows) && (1..=1000).contains(&cols),
        InvalidRequest
    );
    Ok(PtySize {
        rows,
        cols,
        ..Default::default()
    })
}
fn shell_path(request: Option<String>) -> Result<String> {
    let shell =
        request.unwrap_or_else(|| std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()));
    let list = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    ensure!(
        Path::new(&shell).is_absolute()
            && (shell == "/bin/sh" || list.lines().any(|s| s.trim() == shell))
            && Path::new(&shell).is_file(),
        InvalidRequest
    );
    Ok(shell)
}
fn branch(dir: &Path) -> Option<String> {
    let path = dir.join(".git/HEAD");
    if !dir.join(".git").symlink_metadata().ok()?.is_dir()
        || !path.symlink_metadata().ok()?.is_file()
    {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(1024)
        .read_to_string(&mut text)
        .ok()?;
    let name = text.strip_prefix("ref: refs/heads/")?.trim_end();
    (!name.chars().any(char::is_control)).then(|| name.to_owned())
}

impl Terminal {
    fn spawn(project: Uuid, dir: &Path, shell: &str, size: PtySize) -> Result<Self> {
        let pair = native_pty_system().openpty(size)?;
        let mut io = filedescriptor::FileDescriptor::dup(
            &pair.master.as_raw_fd().ok_or(TerminalUnavailable)?,
        )?;
        io.set_non_blocking(true)?;
        let mut cmd = CommandBuilder::new(shell);
        cmd.arg("-i");
        cmd.cwd(dir);
        cmd.env_clear();
        for key in [
            "HOME",
            "USER",
            "LOGNAME",
            "PATH",
            "LANG",
            "LC_CTYPE",
            "TMPDIR",
            "SSH_AUTH_SOCK",
            "XDG_CONFIG_HOME",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.env("SHELL", shell);
        cmd.env("PWD", dir);
        cmd.env("TERM", "xterm-256color");
        cmd.env("TERM_PROGRAM", "Daedalus");
        let mut child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);
        let Some(leader) = child.process_id().and_then(|n| Pid::from_raw(n as i32)) else {
            let _ = child.kill();
            let _ = child.wait();
            bail!(TerminalUnavailable)
        };
        Ok(Self {
            project,
            id: Uuid::new_v4(),
            leader,
            master: pair.master,
            child,
            io,
            pending: Vec::new(),
            exit: None,
        })
    }

    fn flush_input(&mut self) -> Result<()> {
        while !self.pending.is_empty() {
            match self.io.write(&self.pending) {
                Ok(0) => bail!(NotActive),
                Ok(n) => {
                    self.pending.drain(..n);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    fn send(&mut self, data: Vec<u8>) -> Result<()> {
        ensure!(!data.is_empty() && data.len() <= CHUNK, InvalidRequest);
        ensure!(self.exit.is_none(), NotActive);
        self.flush_input()?;
        ensure!(self.pending.len() + data.len() <= CHUNK * 4, TerminalBusy);
        self.pending.extend(data);
        self.flush_input()
    }

    fn processes(&self) -> Result<Vec<Process>> {
        let tty = self.master.tty_name().ok_or(TerminalUnavailable)?;
        let tty = tty.strip_prefix("/dev")?;
        let out = Command::new("/bin/ps")
            .env_clear()
            .arg("-t")
            .arg(tty)
            .args(["-o", "pid="])
            .output()?;
        let foreground = self.master.process_group_leader();
        let mut members = Vec::new();
        for raw in std::str::from_utf8(&out.stdout)?.split_whitespace() {
            let Some(pid) = raw.parse().ok().and_then(Pid::from_raw) else {
                continue;
            };
            if getsid(Some(pid)) != Ok(self.leader) {
                continue;
            }
            if let Ok(group) = getpgid(Some(pid)) {
                members.push(Process {
                    pid: pid.as_raw_pid() as u32,
                    group: group.as_raw_pid() as u32,
                    foreground: foreground == Some(group.as_raw_pid()),
                });
            }
        }
        Ok(members)
    }

    // A pipeline may outlive its first process. Check a current member,
    // not just the group leader, before signalling the group.
    fn belongs(&self, member: &Process) -> bool {
        let Some(pid) = Pid::from_raw(member.pid as i32) else {
            return false;
        };
        member.group > 1
            && member.group != self.leader.as_raw_pid() as u32
            && getsid(Some(pid)) == Ok(self.leader)
            && getpgid(Some(pid)).is_ok_and(|g| g.as_raw_pid() as u32 == member.group)
    }

    fn signal(&self, members: &[Process], signal: Signal) {
        let mut signalled = std::collections::BTreeSet::new();
        for m in members {
            if self.belongs(m)
                && signalled.insert(m.group)
                && let Some(group) = Pid::from_raw(m.group as i32)
            {
                let _ = kill_process_group(group, signal);
            }
        }
    }

    fn stop_jobs(&self) {
        let members = self.processes().unwrap_or_default();
        self.signal(&members, Signal::HUP);
        for _ in 0..10 {
            if !members.iter().any(|m| self.belongs(m)) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        self.signal(&members, Signal::KILL);
    }

    fn read(&mut self) -> Result<Reply> {
        if self.exit.is_none() {
            self.flush_input()?;
        }
        let mut bytes = [0; CHUNK];
        let mut n = 0;
        for attempt in 0..2 {
            match self.io.read(&mut bytes) {
                Ok(count) => {
                    n = count;
                    break;
                }
                Err(e) if e.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => break,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    if attempt == 0 {
                        thread::sleep(Duration::from_millis(15));
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        if n == 0
            && self.exit.is_none()
            && let Some(status) = self.child.try_wait()?
        {
            self.exit = Some(status.exit_code());
            self.stop_jobs();
            return self.read();
        }
        Ok(Reply::TerminalData {
            project: self.project,
            id: self.id,
            bytes: STANDARD.encode(&bytes[..n]),
            exit: if n == 0 { self.exit } else { None },
        })
    }

    fn shutdown(mut self) {
        if self.exit.is_some() {
            return;
        }
        self.stop_jobs();
        drop(self.io);
        drop(self.master);
        for _ in 0..10 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = kill_process_group(self.leader, Signal::KILL);
        let _ = self.child.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(t) = self.running.take() {
            t.shutdown();
        }
    }
}

impl Session {
    pub fn handle(
        &mut self,
        workspace: &Workspace,
        root: &Root,
        project: Uuid,
        op: TerminalOp,
    ) -> Reply {
        use TerminalOp::*;
        let result = (|| -> Result<Reply> {
            let id = match &op {
                Open { .. } => {
                    ensure!(!self.used, PermissionDenied);
                    let dir = workspace.authorized_root(root, project)?;
                    let Open { shell, rows, cols } = op else {
                        unreachable!()
                    };
                    let shell = shell_path(shell)?;
                    let cwd = dir.to_str().ok_or(InvalidRequest)?.to_owned();
                    let term = Terminal::spawn(project, &dir, &shell, size(rows, cols)?)?;
                    let reply = Reply::TerminalOpened {
                        project,
                        id: term.id,
                        pid: term.leader.as_raw_pid() as u32,
                        cwd,
                        branch: branch(&dir),
                        shell,
                    };
                    self.used = true;
                    self.running = Some(term);
                    return Ok(reply);
                }
                Write { id, .. }
                | Resize { id, .. }
                | Read { id }
                | Interrupt { id }
                | Processes { id }
                | StopJob { id, .. }
                | Close { id } => *id,
            };
            let term = self.running.as_mut().ok_or(NotActive)?;
            ensure!(term.id == id && term.project == project, PermissionDenied);
            match op {
                Open { .. } => unreachable!(),
                Close { .. } => {
                    self.running.take().ok_or(NotActive)?.shutdown();
                }
                Write { bytes, .. } => {
                    term.send(STANDARD.decode(bytes).map_err(|_| InvalidRequest)?)?
                }
                Interrupt { .. } => term.send(vec![3])?,
                Resize { rows, cols, .. } => term.master.resize(size(rows, cols)?)?,
                Read { .. } => return term.read(),
                StopJob { group, .. } => {
                    ensure!(term.exit.is_none(), NotActive);
                    let members = term.processes()?;
                    let member = members
                        .iter()
                        .find(|m| m.group == group && term.belongs(m))
                        .ok_or(PermissionDenied)?;
                    let verified = Pid::from_raw(member.group as i32).ok_or(PermissionDenied)?;
                    kill_process_group(verified, Signal::TERM)?;
                }
                Processes { .. } => {
                    let mut processes = term.processes()?;
                    let truncated = processes.len() > 128;
                    processes.truncate(128);
                    return Ok(Reply::TerminalProcesses {
                        project,
                        id,
                        processes,
                        truncated,
                    });
                }
            }
            Ok(Reply::TerminalAck { project, id })
        })();
        result.unwrap_or_else(|e| {
            if e.is::<ErrorCode>() {
                failure(e)
            } else {
                Reply::error(TerminalUnavailable)
            }
        })
    }
}
