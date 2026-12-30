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

// stdin closes before this guard. Allow the worker's EOF watcher to stop
// private provider groups, then enforce the original group kill and reap.
struct WorkerGuard(Guard);
impl Drop for WorkerGuard {
    fn drop(&mut self) {
        use rustix::process::{WaitIdOptions as W, waitid};
        if let Some(pid) = self.0.0.as_ref().and_then(|c| Pid::from_raw(c.id() as i32)) {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(300)
                && matches!(
                    waitid(
                        rustix::process::WaitId::Pid(pid),
                        W::EXITED | W::NOWAIT | W::NOHANG
                    ),
                    Ok(None)
                )
            {
                thread::sleep(Duration::from_millis(5));
            }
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

fn deliver(
    writer: &mut impl Write,
    mut data: &[u8],
    mut check: impl FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    while !data.is_empty() {
        check()?;
        match writer.write(data) {
            Ok(0) => anyhow::bail!("Entrada cerrada"),
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(POLL_INTERVAL),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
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
    let mut command = Command::new(exe);
    command
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);

    let child = command
        .spawn()
        .map_err(|_| anyhow!("No se pudo iniciar el worker"))?;
    let mut worker = WorkerGuard(Guard(Some(child)));
    let guard = &mut worker.0;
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
    use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
    fcntl_setfl(&stdin, fcntl_getfl(&stdin)? | OFlags::NONBLOCK)?;
    let send = |stdin: &mut std::process::ChildStdin,
                data: &[u8],
                tick: &mut dyn FnMut() -> anyhow::Result<()>| {
        deliver(stdin, data, || {
            anyhow::ensure!(!cancelled(), "Cancelado");
            anyhow::ensure!(
                started.elapsed() < MAX_RUNTIME,
                legion::cycle::Failure::Timeout
            );
            tick()
        })
    };
    send(&mut stdin, input, &mut tick)?;
    send(&mut stdin, b"\n", &mut tick)?;
    let mut completed = None;
    loop {
        anyhow::ensure!(!cancelled(), "Cancelado");
        tick()?;
        anyhow::ensure!(
            started.elapsed() < MAX_RUNTIME,
            legion::cycle::Failure::Timeout
        );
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
                    send(&mut stdin, &[1], &mut tick)?;
                }
                WorkerEvent::Progress(line) => progress(&line)?,
                WorkerEvent::Complete(receipt, edges) => completed = Some((receipt, edges)),
                WorkerEvent::Throttled { after } => {
                    return Err(legion::cycle::Throttle(after).into());
                }
                WorkerEvent::ChatFailed(cause) => return Err(cause.into()),
                WorkerEvent::Failed(message) => anyhow::bail!("Worker falló: {message}"),
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => anyhow::bail!("Worker terminó sin completar"),
        }
    }
}

#[test]
fn blocked_input_remains_cancellable() {
    let (mut writer, _peer) = std::os::unix::net::UnixStream::pair().unwrap();
    writer.set_nonblocking(true).unwrap();
    let mut polls = 0;
    let err = deliver(&mut writer, &vec![0; 4 * 1024 * 1024], || {
        polls += 1;
        anyhow::ensure!(polls < 3, "Cancelado");
        Ok(())
    })
    .unwrap_err();
    assert_eq!(err.to_string(), "Cancelado");
}
