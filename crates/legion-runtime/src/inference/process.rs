use rustix::process::{Pid, Signal, WaitIdOptions as W, kill_process_group, waitid};
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::Mutex;

// Serialize spawn and registration against EOF, including parallel subtasks.
static GROUPS: Mutex<Option<Vec<Pid>>> = Mutex::new(Some(Vec::new()));

pub(crate) fn cancel_providers() {
    if let Some(groups) = GROUPS.lock().unwrap_or_else(|e| e.into_inner()).take() {
        for group in groups {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
}

pub(super) struct Provider {
    child: Child,
    group: Pid,
    done: bool,
}
impl Provider {
    pub(super) fn spawn(mut command: Command) -> io::Result<Self> {
        let mut active = GROUPS.lock().unwrap_or_else(|e| e.into_inner());
        let groups = active
            .as_mut()
            .ok_or_else(|| io::Error::other("Worker cerrado"))?;
        let child = command.process_group(0).spawn()?;
        let group = Pid::from_raw(child.id() as i32).expect("positive child PID");
        groups.push(group);
        Ok(Self {
            child,
            group,
            done: false,
        })
    }

    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        // Keep the leader waitable until group cleanup to prevent PID reuse.
        if waitid(
            rustix::process::WaitId::Pid(self.group),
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
