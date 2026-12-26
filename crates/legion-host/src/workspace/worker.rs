#![forbid(unsafe_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use legion::cycle::WorkerEvent;
use rustix::process::{Pid, Signal, kill_process_group};

const MAX_LINE: usize = 2 * 1024 * 1024;
const CHANNEL_CAPACITY: usize = 8;
const POLL_INTERVAL: Duration = Duration::from_millis(40);
const MAX_RUNTIME: Duration = Duration::from_secs(60 * 60);

// Keep the leader unreaped until termination or successful completion. This
// prevents a reused PID from ever being targeted by cancellation.
pub(super) struct Guard(pub(super) Option<Child>);
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
                let _ = kill_process_group(group, Signal::KILL);
            }
            let _ = child.wait();
        }
    }
}

fn read_event(reader: &mut impl BufRead) -> anyhow::Result<WorkerEvent> {
    let mut line = Vec::new();
    reader
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', &mut line)?;
    anyhow::ensure!(
        line.len() <= MAX_LINE && line.last() == Some(&b'\n'),
        "Evento incompleto o demasiado grande"
    );
    Ok(serde_json::from_slice(&line)?)
}

pub(super) fn run(
    input: &[u8],
    cancel: &AtomicBool,
    tick: impl FnMut() -> anyhow::Result<()>,
    verified: impl FnMut(&legion::cycle::Barrier) -> anyhow::Result<()>,
    progress: impl FnMut(&str) -> anyhow::Result<()>,
) -> anyhow::Result<(String, Vec<legion::Edge>)> {
    supervise(
        "cycle-worker",
        input,
        || cancel.load(Ordering::Acquire),
        tick,
        verified,
        progress,
    )
}

pub(super) fn chat(
    input: &[u8],
    cancelled: impl Fn() -> bool,
    progress: impl FnMut(&str) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    supervise(
        "chat-worker",
        input,
        cancelled,
        || Ok(()),
        |_| anyhow::bail!("Evento de ciclo inesperado"),
        progress,
    )
    .map(|_| ())
}

fn supervise(
    mode: &str,
    input: &[u8],
    cancelled: impl Fn() -> bool,
    mut tick: impl FnMut() -> anyhow::Result<()>,
    mut verified: impl FnMut(&legion::cycle::Barrier) -> anyhow::Result<()>,
    mut progress: impl FnMut(&str) -> anyhow::Result<()>,
) -> anyhow::Result<(String, Vec<legion::Edge>)> {
    let started = Instant::now();
    if cancelled() {
        return Err(anyhow!("Cancelado"));
    }

    tick()?;
    let exe = std::env::current_exe()
        .map_err(|_| anyhow!("No se pudo localizar el ejecutable actual"))?;
    let mut command = Command::new(exe.with_file_name("legion"));
    command
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);

    let child = command
        .spawn()
        .map_err(|_| anyhow!("No se pudo iniciar el worker"))?;
    let mut guard = Guard(Some(child));
    let child = guard.0.as_mut().expect("proceso recién creado");
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow!("Worker sin entrada"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("Worker sin salida"))?;
    let (tx, rx) = mpsc::sync_channel(CHANNEL_CAPACITY);
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let event = read_event(&mut reader);
            let more = matches!(
                event,
                Ok(WorkerEvent::Progress(_) | WorkerEvent::Barrier(_))
            );
            if tx.send(event).is_err() || !more {
                break;
            }
        }
    });
    // The sibling immediately reads a single bounded request. Keep the writer
    // alive after the newline so EOF signals loss of the host.
    tick()?;
    stdin.write_all(input)?;
    stdin.write_all(b"\n")?;
    let mut completed = None;
    loop {
        anyhow::ensure!(!cancelled(), "Cancelado");
        tick()?;
        anyhow::ensure!(started.elapsed() < MAX_RUNTIME, "Tiempo agotado");
        if completed.is_some() {
            if let Some(status) = child.try_wait()? {
                guard.0 = None;
                anyhow::ensure!(status.success(), "Worker terminó con error");
                return completed.ok_or_else(|| anyhow!("Resultado ausente"));
            }
            thread::sleep(POLL_INTERVAL);
            continue;
        }
        let event = rx.recv_timeout(POLL_INTERVAL);
        tick()?;
        match event {
            Ok(event) => match event? {
                WorkerEvent::Barrier(point) => {
                    verified(&point)?;
                    tick()?;
                    stdin.write_all(&[1])?;
                }
                WorkerEvent::Progress(line) => progress(&line)?,
                WorkerEvent::Complete(receipt, edges) => completed = Some((receipt, edges)),
                WorkerEvent::Throttled { after } => {
                    return Err(legion::cycle::Throttle(after).into());
                }
                WorkerEvent::Failed(message) => anyhow::bail!("Worker falló: {message}"),
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => anyhow::bail!("Worker terminó sin completar"),
        }
    }
}
