//! Only the launcher has the two inherited pipes. The public socket can
//! redeem one fresh proof but cannot ask the host to mint another one.
use super::{Capabilities, Channel, EngineCapability, Grants, Ticket};
use anyhow::{Result, ensure};
use std::{
    io::{Read, Write},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

const TTL: Duration = Duration::from_secs(60);
type Grant = (Capabilities, Option<crate::workspace::files::Root>);

#[derive(Default)]
pub(crate) struct Tickets {
    pub(super) grants: Grants,
    pub(super) launcher_open: bool,
    pending: Option<(Uuid, Instant)>,
    controller: Weak<Controller>,
}

pub(super) struct Controller {
    revoked: AtomicBool,
    disconnect: Box<dyn Fn() + Send + Sync>,
}

impl Controller {
    pub fn revoked(&self) -> bool {
        self.revoked.load(Ordering::Acquire)
    }
}

impl Tickets {
    fn rotate(&mut self, now: Instant) -> Uuid {
        if let Some(old) = self.controller.upgrade() {
            old.revoked.store(true, Ordering::Release);
            (old.disconnect)();
        }
        let key = Uuid::new_v4();
        self.pending = Some((key, now + TTL));
        key
    }

    fn consume(&mut self, key: Uuid, now: Instant) -> bool {
        if self.pending.is_some_and(|(proof, _)| proof == key) {
            return self.pending.take().is_some_and(|(_, until)| now < until);
        }
        false
    }

    pub(super) fn redeem(
        &mut self,
        key: Uuid,
        stream: &impl Channel,
        owner: &mut Option<Arc<Controller>>,
    ) -> Result<Option<Grant>> {
        if !self.consume(key, Instant::now()) {
            return Ok(self.grants.remove(&key));
        }
        let control = Arc::new(Controller {
            revoked: AtomicBool::new(false),
            disconnect: stream.disconnect_handle()?,
        });
        self.controller = Arc::downgrade(&control);
        *owner = Some(control);
        let mut grant = Capabilities::default();
        grant.engine.insert(EngineCapability::SessionControl);
        Ok(Some((grant, None)))
    }
}

fn issue(tickets: &Ticket) -> Result<()> {
    let key = tickets
        .lock()
        .map_err(|_| anyhow::anyhow!("Control interrumpido"))?
        .rotate(Instant::now());
    // Release the lock before writing. A stalled launcher cannot block guests.
    let mut pipe = std::io::stdout().lock();
    writeln!(pipe, "{key}")?;
    pipe.flush()?;
    Ok(())
}

pub(crate) fn start(grants: Grants, renewable: bool) -> Result<Ticket> {
    let tickets = Arc::new(Mutex::new(Tickets {
        grants,
        launcher_open: renewable,
        ..Default::default()
    }));
    if renewable {
        use std::os::{fd::AsFd, unix::fs::FileTypeExt};
        let input = std::fs::File::from(std::io::stdin().as_fd().try_clone_to_owned()?);
        ensure!(
            input.metadata()?.file_type().is_fifo(),
            "La renovación requiere una tubería privada de entrada"
        );
        issue(&tickets)?;
        let shared = tickets.clone();
        std::thread::Builder::new()
            .name("desktop-renewal".into())
            .spawn(move || {
                let mut input = input;
                let mut request = [0; 6];
                while input.read_exact(&mut request).is_ok() && &request == b"renew\n" {
                    if issue(&shared).is_err() {
                        break;
                    }
                }
                if let Ok(mut state) = shared.lock() {
                    state.launcher_open = false;
                }
            })?;
    }
    Ok(tickets)
}

#[test]
fn rotating_proof_is_unique_single_use_and_monotonic() {
    let mut state = Tickets::default();
    let now = Instant::now();
    let first = state.rotate(now);
    let next = state.rotate(now);
    assert!(!state.consume(first, now));
    assert!(!state.consume(Uuid::new_v4(), now));
    assert!(state.consume(next, now));
    assert!(!state.consume(next, now));
    let expired = state.rotate(now);
    assert!(!state.consume(expired, now + TTL));
}
