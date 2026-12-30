//! Non-blocking admission. A stalled project cannot occupy every worker.
use legion_protocol::ErrorCode;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Slots(Mutex<HashMap<Uuid, usize>>);
pub(super) struct Permit {
    pool: Arc<Slots>,
    project: Uuid,
}

impl Slots {
    pub fn busy(&self) -> bool {
        !self.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    pub fn worker(self: &Arc<Self>, project: Uuid) -> anyhow::Result<Permit> {
        self.acquire(project, 4, 16, ErrorCode::ProfileBusy)
    }
    pub fn write(self: &Arc<Self>, project: Uuid) -> anyhow::Result<Permit> {
        self.acquire(project, 1, 16, ErrorCode::TaskConflict)
    }
    fn acquire(
        self: &Arc<Self>,
        project: Uuid,
        local: usize,
        total: usize,
        error: ErrorCode,
    ) -> anyhow::Result<Permit> {
        let mut counts = self.0.lock().map_err(|_| ErrorCode::StorageError)?;
        anyhow::ensure!(
            counts.get(&project).copied().unwrap_or_default() < local,
            error
        );
        anyhow::ensure!(
            counts.values().sum::<usize>() < total,
            ErrorCode::ProfileBusy
        );
        *counts.entry(project).or_default() += 1;
        Ok(Permit {
            pool: self.clone(),
            project,
        })
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        let mut counts = self.pool.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = counts.get_mut(&self.project) {
            *n -= 1;
            if *n == 0 {
                counts.remove(&self.project);
            }
        }
    }
}

#[test]
fn admission_is_bounded_and_releases_capacity_on_drop() {
    let pool = Arc::new(Slots::default());
    let writes = Arc::new(Slots::default());
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    assert!(!pool.busy());
    let write = writes.write(a).unwrap();
    assert!(writes.write(a).is_err());
    assert!(writes.write(b).is_ok());
    drop(write);
    assert!(writes.write(a).is_ok());
    let mut held = Vec::new();
    for p in [a, b, Uuid::new_v4(), Uuid::new_v4()] {
        for _ in 0..4 {
            held.push(pool.worker(p).unwrap());
        }
        assert!(pool.worker(p).is_err());
    }
    assert!(pool.worker(Uuid::new_v4()).is_err());
    assert!(pool.busy());
    held.pop();
    assert!(pool.worker(Uuid::new_v4()).is_ok());
    drop(held);
    assert!(!pool.busy());
}
