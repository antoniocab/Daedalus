//! Only running segments spend time. Reserve ahead so an abrupt exit cannot
//! refund the last segment, even if the system clock changes while offline.
use anyhow::{Result, ensure};
use legion::{
    Store,
    cycle::{Barrier, GoalBoundary},
};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

const SLICE_MS: u64 = 1000;

pub(super) struct Clock {
    initial: u64,
    limit: u64,
    started: Instant,
    reserved: Cell<u64>,
    group_limit: Option<Duration>,
    group_started: Cell<Option<Instant>>,
}

impl Clock {
    pub fn start(store: &mut Store, id: i64, seconds: u64, group: Option<u64>) -> Result<Self> {
        ensure!(
            (1..=3600).contains(&seconds),
            "Presupuesto de tiempo inválido"
        );
        let initial = store.cycle_charge(id)?;
        let limit = seconds * 1000;
        ensure!(
            initial < limit,
            "Presupuesto de tiempo agotado · {limit} ms"
        );
        let clock = Self {
            initial,
            limit,
            started: Instant::now(),
            reserved: Cell::new(initial),
            group_limit: group.map(Duration::from_secs),
            group_started: Cell::new(None),
        };
        clock.reserve(store, id)?;
        store.cycle_progress(
            id,
            &format!("Tiempo activo · {initial} de {limit} ms al iniciar el tramo"),
        )?;
        Ok(clock)
    }

    fn elapsed(&self) -> u64 {
        self.initial + self.started.elapsed().as_nanos().div_ceil(1_000_000) as u64
    }

    pub fn check(&self) -> Result<()> {
        ensure!(
            self.elapsed() < self.limit,
            "Presupuesto de tiempo agotado · {} ms",
            self.limit
        );
        if let (Some(limit), Some(start)) = (self.group_limit, self.group_started.get()) {
            ensure!(
                start.elapsed() < limit,
                "Tiempo de subagentes agotado · {} s",
                limit.as_secs()
            );
        }
        Ok(())
    }

    pub fn needs_slice(&self) -> bool {
        self.reserved.get() < self.limit && self.elapsed() + SLICE_MS / 2 >= self.reserved.get()
    }

    pub fn reserve(&self, store: &mut Store, id: i64) -> Result<()> {
        self.check()?;
        let amount = self.limit.min(self.elapsed() + SLICE_MS);
        store.set_cycle_charge(id, amount)?;
        self.reserved.set(amount);
        Ok(())
    }

    pub fn boundary(&self, point: &Barrier) {
        let start = matches!(
            point,
            Barrier::Goal(GoalBoundary::Wave(_) | GoalBoundary::Repair(_))
        );
        self.group_started.set(start.then(Instant::now));
    }

    pub fn charge(&self) -> u64 {
        self.elapsed().min(self.limit)
    }

    pub fn settle(&self, store: &mut Store, id: i64) -> Result<()> {
        store.set_cycle_charge(id, self.charge())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crash_keeps_reservation_but_clean_stop_returns_unused_time() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("db");
        let mut store = Store::open(&path, dir.path())?;
        let id = store.claim_host_cycle("test", "clock")?.0.id;
        let mut first = Clock::start(&mut store, id, 10, None)?;
        first.started -= Duration::from_secs(2);
        assert!(first.needs_slice());
        first.reserve(&mut store, id)?;
        let charged = store.cycle_charge(id)?;
        assert!(charged >= 3000);
        drop(store);
        let mut store = Store::open(&path, dir.path())?;
        let next = Clock::start(&mut store, id, 10, None)?;
        assert_eq!(next.initial, charged);
        let held = store.cycle_charge(id)?;
        next.settle(&mut store, id)?;
        assert!((charged..held).contains(&store.cycle_charge(id)?));
        store.set_cycle_charge(id, 10_000)?;
        assert!(Clock::start(&mut store, id, 10, None).is_err());
        let other = store.claim_host_cycle("test", "other")?.0.id;
        assert_eq!(store.cycle_charge(other)?, 0);
        let alt = tempfile::tempdir()?;
        let mut foreign = Store::open(&path, alt.path())?;
        assert!(foreign.cycle_charge(id).is_err());
        assert!(foreign.set_cycle_charge(id, 0).is_err());
        Ok(())
    }

    #[test]
    fn repair_has_its_own_deadline_within_the_parent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(&dir.path().join("db"), dir.path())?;
        let id = store.claim_host_cycle("test", "limits")?.0.id;
        let mut clock = Clock::start(&mut store, id, 10, Some(3))?;
        clock.boundary(&Barrier::Goal(GoalBoundary::Repair(0)));
        assert!(clock.group_started.get().is_some());
        clock
            .group_started
            .set(Some(Instant::now() - Duration::from_secs(4)));
        assert!(
            clock
                .check()
                .unwrap_err()
                .to_string()
                .contains("subagentes")
        );
        clock.boundary(&Barrier::Goal(GoalBoundary::Wave(vec![0, 1])));
        clock.started -= Duration::from_secs(10);
        assert!(
            clock
                .check()
                .unwrap_err()
                .to_string()
                .contains("Presupuesto")
        );
        Ok(())
    }
}
