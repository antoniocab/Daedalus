use rustix::process::{Pid, Signal, WaitIdOptions as W, kill_process_group, waitid};
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

// Serialize spawn and registration against EOF, including parallel subtasks.
static GROUPS: Mutex<Option<Vec<Pid>>> = Mutex::new(Some(Vec::new()));

static HOSTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn hosted() -> bool {
    HOSTED.load(Ordering::Acquire)
}

pub(crate) fn watch_worker() -> anyhow::Result<std::sync::mpsc::Receiver<()>> {
    let barrier = legion_client::unix::watch_barrier_with(cancel_providers)?;
    HOSTED.store(true, Ordering::Release);
    Ok(barrier)
}

// A separate leader for each hosted invocation. Only the worker owns the
// write end (close-on-exec), so even SIGKILL of a frozen worker produces EOF.
// Never accept a process group from a message or a file.
pub fn provider_guard() -> io::Result<()> {
    let pid = rustix::process::getpid();
    if rustix::process::getpgrp() != pid {
        return Err(io::Error::other("El vigilante requiere un grupo privado"));
    }
    let _ = io::stdin().read_exact(&mut [0]);
    kill_process_group(pid, Signal::KILL)?;
    Ok(())
}

struct Leader(Child);

impl Leader {
    fn start() -> io::Result<Self> {
        Command::new(std::env::current_exe()?)
            .arg("provider-guard")
            .process_group(0)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(Self)
    }
}

impl Drop for Leader {
    fn drop(&mut self) {
        // Also reap the guard if spawning the provider failed.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn cancel_providers() {
    if let Some(groups) = GROUPS.lock().unwrap_or_else(|e| e.into_inner()).take() {
        for group in groups {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
}

pub(crate) struct Provider {
    child: Child,
    group: Pid,
    _leader: Option<Leader>,
    done: bool,
}
impl Provider {
    pub(crate) fn spawn(mut command: Command) -> io::Result<Self> {
        let mut active = GROUPS.lock().unwrap_or_else(|e| e.into_inner());
        let groups = active
            .as_mut()
            .ok_or_else(|| io::Error::other("Worker cerrado"))?;
        let leader = hosted().then(Leader::start).transpose()?;
        let pgid = leader.as_ref().map_or(0, |l| l.0.id() as i32);
        let child = command.process_group(pgid).spawn()?;
        let group = Pid::from_raw(pgid).unwrap_or_else(|| Pid::from_child(&child));
        groups.push(group);
        Ok(Self {
            child,
            group,
            _leader: leader,
            done: false,
        })
    }

    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        // Observe the provider itself. The group leader may be a separate guard.
        if waitid(
            rustix::process::WaitId::Pid(Pid::from_child(&self.child)),
            W::EXITED | W::NOWAIT | W::NOHANG,
        )?
        .is_none()
        {
            return Ok(None);
        }
        self.finish().map(Some)
    }

    fn finish(&mut self) -> io::Result<ExitStatus> {
        let mut active = GROUPS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(groups) = active.as_mut() {
            let _ = kill_process_group(self.group, Signal::KILL);
            groups.retain(|pid| *pid != self.group);
        }
        drop(active);
        self.done = true;
        self.child.wait()
    }
}
impl Drop for Provider {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.finish();
        }
    }
}
