//! Durable quota waits are separate from human holds and approval checkpoints.
use super::{CycleError, State, Store, transitions};
use crate::{
    cycle::Admission,
    quota::{self, Action, Decision, Policy, Pool, Request, Window},
};
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

/// Final charge retained by the host until the corresponding write commits.
pub struct CycleCharge {
    pub binding: Uuid,
    pub pool: Pool,
    pub key: String,
    pub cost: u16,
    pub admission: Box<Admission>,
}

pub struct Wait {
    pub project: Uuid,
    pub goal: i64,
    pub next: u64,
    pub binding: Uuid,
    pub admission: Admission,
}

impl Store {
    pub fn cooldown(&self, profile: Uuid) -> Result<Option<u64>> {
        Ok(self
            .db
            .query_row(
                "SELECT until_utc FROM quota_cooldown WHERE profile=?",
                [profile.to_string()],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn throttle_profile(&mut self, profile: Uuid, until: u64) -> Result<()> {
        let tx = self.db.transaction()?;
        Self::throttle_in(&tx, profile, until)?;
        tx.commit()?;
        Ok(())
    }
    fn throttle_in(tx: &rusqlite::Transaction<'_>, profile: Uuid, until: u64) -> Result<()> {
        tx.execute("INSERT INTO quota_cooldown VALUES(?,?) ON CONFLICT(profile) DO UPDATE SET until_utc=max(until_utc,excluded.until_utc)",params![profile.to_string(),until])?;
        tx.execute(
            "UPDATE usage_cache SET failed=1 WHERE profile=?",
            [profile.to_string()],
        )?;
        Ok(())
    }
    pub fn quota_control(&mut self, id: i64, pause: bool) -> Result<bool> {
        let (from, to, detail) = if pause {
            ("quota", "quota_hold", "Cuota · pausa manual")
        } else {
            (
                "quota_hold",
                "quota",
                "Cuota · comprobación autorizada por el usuario",
            )
        };
        let tx = self.db.transaction()?;
        if tx.execute("UPDATE cycle_checkpoints SET phase=? WHERE goal=? AND phase=? AND goal IN (SELECT id FROM goals WHERE project=? AND state='paused')",params![to,id,from,self.project])?==0{return Ok(false);}
        if !pause {
            tx.execute(
                "UPDATE quota_schedule SET wake=COALESCE(wake,?) WHERE goal=?",
                params![unix_time()?, id],
            )?;
        }
        transitions::record(&tx, &self.project, id, State::Paused, detail)?;
        tx.commit()?;
        Ok(true)
    }
    /// Only automatic waits for roots authorized in this launch keep the host alive.
    pub fn quota_pending(&self, roots: &[std::path::PathBuf]) -> Result<bool> {
        let mut stmt = self.db.prepare(
            "SELECT DISTINCT p.root FROM quota_schedule q
            JOIN goals g ON g.id=q.goal JOIN cycle_checkpoints c ON c.goal=g.id
            JOIN projects p ON p.id=g.project
            WHERE g.state='paused' AND c.phase='quota' AND q.wake IS NOT NULL AND p.root IS NOT NULL",
        )?;
        for row in stmt.query_map([], |r| r.get::<_, String>(0))? {
            let path = std::path::PathBuf::from(row?);
            if roots.contains(&path) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn quota_due(&self, now: u64) -> Result<Vec<Wait>> {
        let mut stmt=self.db.prepare("SELECT g.project,q.goal,q.wake,q.binding,q.payload FROM quota_schedule q JOIN goals g ON g.id=q.goal JOIN cycle_checkpoints c ON c.goal=g.id WHERE g.state='paused' AND c.phase='quota' AND q.wake<=? ORDER BY q.wake,q.goal")?;
        let mut rows = stmt.query([now])?;
        let mut waits = Vec::new();
        while let Some(r) = rows.next()? {
            waits.push(Wait {
                project: r.get::<_, String>(0)?.parse()?,
                goal: r.get(1)?,
                next: r.get(2)?,
                binding: r.get::<_, String>(3)?.parse()?,
                admission: serde_json::from_str(&r.get::<_, String>(4)?)?,
            });
        }
        Ok(waits)
    }
    pub fn quota_wait(
        &mut self,
        id: i64,
        binding: Uuid,
        admission: &Admission,
        wake: Option<u64>,
        reason: &str,
        throttled: bool,
    ) -> Result<()> {
        self.cycle_label(id, State::Running)?;
        let tx = self.db.transaction()?;
        Self::quota_wait_in(
            &tx,
            &self.project,
            id,
            (binding, admission),
            wake,
            reason,
            throttled,
        )?;
        tx.commit()?;
        Ok(())
    }

    fn quota_wait_in(
        tx: &rusqlite::Transaction<'_>,
        project: &str,
        id: i64,
        (binding, admission): (Uuid, &Admission),
        wake: Option<u64>,
        reason: &str,
        throttled: bool,
    ) -> Result<()> {
        let human=tx.prepare("SELECT 1 FROM cycle_checkpoints WHERE goal=? AND (phase='requested' OR phase GLOB '*_requested')")?.exists([id])?;
        tx.execute("INSERT OR IGNORE INTO quota_schedule(goal) VALUES(?)", [id])?;
        let retry: bool =
            tx.query_row("SELECT retry FROM quota_schedule WHERE goal=?", [id], |r| {
                r.get(0)
            })?;
        let automatic = !human && !(throttled && retry);
        let phase = if wake.is_some() && automatic {
            "quota"
        } else {
            "quota_hold"
        };
        let msg = match wake {
            Some(t) if automatic => format!("Cuota · {reason} · próxima comprobación UTC {t}"),
            _ => format!("Cuota · {reason} · espera manual, sin reenvío automático"),
        };
        tx.execute(
            "UPDATE quota_schedule SET wake=?,binding=?,payload=?,retry=max(retry,?) WHERE goal=?",
            params![
                wake,
                binding.to_string(),
                serde_json::to_string(admission)?,
                throttled,
                id
            ],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO cycle_checkpoints(goal,phase) VALUES(?,?)",
            params![id, phase],
        )?;
        transitions::transition(tx, project, id, State::Running, State::Paused, &msg)
    }
    pub fn quota_defer(&mut self, id: i64, next: Option<u64>, reason: &str) -> Result<()> {
        self.cycle_label(id, State::Paused)?;
        let tx = self.db.transaction()?;
        ensure!(
            tx.execute(
                "UPDATE cycle_checkpoints SET phase=? WHERE goal=? AND phase='quota'",
                params![
                    if next.is_some() {
                        "quota"
                    } else {
                        "quota_hold"
                    },
                    id
                ]
            )? == 1,
            CycleError::NotActive
        );
        tx.execute(
            "UPDATE quota_schedule SET wake=? WHERE goal=?",
            params![next, id],
        )?;
        transitions::record(&tx, &self.project, id, State::Paused, reason)?;
        tx.commit()?;
        Ok(())
    }
    pub fn quota_resume(&mut self, w: &Wait) -> Result<()> {
        ensure!(self.project == w.project.to_string(), CycleError::NotActive);
        let id = w.goal;
        let tx = self.db.transaction()?;
        ensure!(tx.execute("UPDATE quota_schedule SET wake=NULL,payload=NULL WHERE goal=? AND wake=? AND binding=?",params![id,w.next,w.binding.to_string()])?==1,CycleError::NotActive);
        ensure!(
            tx.execute(
                "DELETE FROM cycle_checkpoints WHERE goal=? AND phase='quota'",
                [id]
            )? == 1,
            CycleError::NotActive
        );
        if let Some(stage) = &w.admission.stage {
            tx.execute(
                "INSERT INTO cycle_checkpoints(goal,phase,payload) VALUES(?,'ready',?)",
                params![id, serde_json::to_string(stage)?],
            )?;
        }
        transitions::transition(
            &tx,
            &self.project,
            id,
            State::Paused,
            State::Running,
            "Cuota disponible · reanudación del paso pendiente",
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn quota_calls(&self, id: i64) -> Result<usize> {
        Ok(self
            .db
            .query_row("SELECT calls FROM quota_schedule WHERE goal=?", [id], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(0))
    }
    /// Without a dispatch, preview the quota and roll everything back.
    /// A manual pause commits only the pause and returns no quota decision.
    /// Otherwise the authorization, reservation and call count commit together.
    pub fn admit_call(
        &mut self,
        id: i64,
        pool: &Pool,
        request: Request,
        window: Window,
        policy: Policy,
        dispatch: Option<&crate::cycle::Barrier>,
    ) -> Result<Option<Decision>> {
        use crate::cycle::{Barrier, GoalBoundary};
        let preview = dispatch.is_none();
        self.cycle_label(
            id,
            if preview {
                State::Paused
            } else {
                State::Running
            },
        )?;
        let now = crate::store::schedule::unix_time()?;
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some(dispatch) = dispatch {
            let pause = match dispatch {
                Barrier::Goal(step) if !matches!(step, GoalBoundary::Stalled) => {
                    Self::goal_boundary_in(&tx, &self.project, id, step, false)?
                }
                Barrier::Verified(point) => {
                    Self::verified_goal_in(&tx, &self.project, id, point, false)?
                }
                _ => anyhow::bail!(CycleError::NotActive),
            };
            if pause {
                tx.commit()?;
                return Ok(None);
            }
        }
        let apply = |action| quota::apply_in(&tx, pool, now, action);
        let current = apply(Action::Configure { policy })?;
        // Never admit on an older balance if a same-second probe reports
        // more use. A later observation resolves the timestamp tie.
        if current.windows.get("limiting").is_some_and(|old| {
            old.observed_at > window.observed_at
                || (old.observed_at == window.observed_at && old.used < window.used)
        }) {
            return Ok(Some(Decision::Stale));
        }
        if current
            .windows
            .get("limiting")
            .is_none_or(|old| old.observed_at < window.observed_at)
        {
            apply(Action::Refresh {
                name: "limiting".into(),
                window,
            })?;
        }
        let decision = apply(Action::Reserve { request })?.decision;
        if decision == Decision::Granted && !preview {
            tx.execute("INSERT INTO quota_schedule(goal,calls) VALUES(?,1) ON CONFLICT(goal) DO UPDATE SET calls=calls+1",[id])?;
            transitions::record(
                &tx,
                &self.project,
                id,
                State::Running,
                &format!("Cuota reservada · {}", pool.provider),
            )?;
            tx.commit()?;
        }
        Ok(Some(decision))
    }
    /// The process has exited. Only retry this transaction, never the worker.
    /// The active generation is checked by the owner under the catalog lock.
    pub fn close_worker(
        &mut self,
        id: i64,
        elapsed_ms: u64,
        result: &Result<(String, Vec<crate::Edge>)>,
        charge: Option<&CycleCharge>,
        cancelled: bool,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let state = if cancelled {
            State::Cancelled
        } else {
            State::Running
        };
        ensure!(
            tx.execute(
                "UPDATE cycle_time SET charged_ms=? WHERE goal=? AND EXISTS
            (SELECT 1 FROM goals WHERE id=? AND project=? AND kind='cycle' AND state=?)",
                params![elapsed_ms, id, id, self.project, state.name()]
            )? == 1,
            CycleError::NotActive
        );
        if let Some(c) = charge {
            let now = unix_time()?;
            quota::apply_in(
                &tx,
                &c.pool,
                now,
                Action::Finish {
                    key: c.key.clone(),
                    actual: c.cost,
                },
            )?;
            if !cancelled
                && let Err(e) = result
                && let Some(limit) = e.downcast_ref::<crate::cycle::Throttle>()
            {
                let wake = limit
                    .0
                    .and_then(|s| now.checked_add(s.max(1)))
                    .filter(|t| *t <= i64::MAX as u64);
                Self::throttle_in(&tx, c.pool.account.parse()?, wake.unwrap_or(now + 60))?;
                let reason = if wake.is_some() {
                    "429 · Retry-After"
                } else {
                    "límite sin plazo confirmado"
                };
                Self::quota_wait_in(
                    &tx,
                    &self.project,
                    id,
                    (c.binding, &c.admission),
                    wake,
                    reason,
                    true,
                )?;
                tx.commit()?;
                return Ok(());
            }
        }
        // Cancellation already recorded its terminal event under the same owner.
        if !cancelled {
            match result {
                Ok((detail, edges)) => Self::finish_in(
                    &tx,
                    &self.project,
                    id,
                    "cycle",
                    State::Review,
                    detail,
                    edges,
                )?,
                Err(error) => Self::finish_in(
                    &tx,
                    &self.project,
                    id,
                    "cycle",
                    State::Failed,
                    &format!("{error:#}"),
                    &[],
                )?,
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn settle_call(&mut self, pool: &Pool, key: String, cost: u16) -> Result<()> {
        quota::apply(
            &mut self.db,
            pool,
            unix_time()?,
            Action::Finish { key, actual: cost },
        )?;
        Ok(())
    }
}
pub(super) fn unix_time() -> Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_allowance_is_shared_across_projects_but_not_profiles() -> Result<()> {
        use crate::quota::{Instance, Priority, Source};
        use std::sync::{Barrier, Mutex};
        let d = tempfile::tempdir()?;
        let mut s = Store::open_catalog(&d.path().join("db"))?;
        let mut jobs = Vec::new();
        for (alias, key) in [("a", "a"), ("b", "a"), ("c", "b")] {
            let path = d.path().join(alias);
            std::fs::create_dir(&path)?;
            let project = s.register_project(&path)?;
            assert!(s.select_project(project)?);
            s.register_account_instance(alias, "codex", "{}", None, Some(&key.repeat(64)))?;
            let binding = s.bindings()?.pop().unwrap();
            let goal = s.claim_host_cycle("test", alias)?.0.id;
            jobs.push((project, goal, binding));
        }
        assert_eq!(jobs[0].2.pool(), jobs[1].2.pool());
        assert_ne!(jobs[0].2.pool(), jobs[2].2.pool());
        let now = unix_time()?;
        let owner = &Mutex::new(s);
        let start = &Barrier::new(jobs.len());
        let results = std::thread::scope(|scope| {
            let threads: Vec<_> = jobs
                .into_iter()
                .map(|(project, goal, b)| {
                    scope.spawn(move || -> Result<_> {
                        let request = Request {
                            key: Uuid::new_v4().to_string(),
                            cost: 100,
                            priority: Priority::Important,
                            instance: Instance {
                                id: b.id.to_string(),
                                project: project.to_string(),
                                role: "executor".into(),
                                model: "mock".into(),
                            },
                        };
                        let window = Window {
                            observed_at: now,
                            ttl: 300,
                            used: 8900,
                            reset_at: now + 18000,
                            duration: 18000,
                            source: Source::Observed,
                        };
                        start.wait();
                        let mut s = owner.lock().unwrap();
                        assert!(s.select_project(project)?);
                        let result = s
                            .admit_call(
                                goal,
                                &b.pool(),
                                request,
                                window,
                                Policy::default(),
                                Some(&crate::cycle::Barrier::Goal(
                                    crate::cycle::GoalBoundary::Plan,
                                )),
                            )?
                            .unwrap();
                        assert_eq!(
                            s.quota_calls(goal)?,
                            usize::from(result == Decision::Granted)
                        );
                        Ok(result)
                    })
                })
                .collect();
            threads
                .into_iter()
                .map(|t| t.join().unwrap())
                .collect::<Result<Vec<_>>>()
        })?;
        assert!(results[..2].contains(&Decision::Granted));
        assert!(results[..2].contains(&Decision::Protected));
        assert_eq!(results[2], Decision::Granted);
        Ok(())
    }

    #[test]
    fn dispatch_rolls_back_if_the_quota_event_fails() -> Result<()> {
        use crate::cycle::{Barrier, GoalBoundary};
        use crate::quota::{Instance, Priority, Source};
        let d = tempfile::tempdir()?;
        let mut s = Store::open(&d.path().join("db"), d.path())?;
        s.register_instance("a", "codex", "{}", None)?;
        let b = s.bindings()?.pop().unwrap();
        let id = s.claim_host_cycle("test", "dispatch")?.0.id;
        let now = unix_time()?;
        let request = Request {
            key: Uuid::new_v4().to_string(),
            cost: 100,
            priority: Priority::Normal,
            instance: Instance {
                id: b.id.to_string(),
                project: s.project_id().into(),
                role: "goal".into(),
                model: "mock".into(),
            },
        };
        let window = Window {
            observed_at: now,
            ttl: 300,
            used: 0,
            reset_at: now + 18000,
            duration: 18000,
            source: Source::Observed,
        };
        s.db.execute_batch(
            "CREATE TEMP TRIGGER fail_charge BEFORE INSERT ON events
            WHEN NEW.detail LIKE 'Cuota reservada%'
            BEGIN SELECT RAISE(ABORT,'quota event failed'); END;",
        )?;
        let err = s
            .admit_call(
                id,
                &b.pool(),
                request,
                window,
                Policy::default(),
                Some(&Barrier::Goal(GoalBoundary::Plan)),
            )
            .unwrap_err();
        assert!(format!("{err:#}").contains("quota event failed"), "{err:#}");
        assert_eq!(s.quota_calls(id)?, 0);
        assert!(!s.db.prepare("SELECT 1 FROM quota_pools")?.exists([])?);
        assert!(
            !s.db
                .prepare("SELECT 1 FROM cycle_checkpoints WHERE goal=?")?
                .exists([id])?
        );
        assert!(
            !s.db
                .prepare("SELECT 1 FROM events WHERE detail LIKE 'Planificación autorizada%'")?
                .exists([])?
        );
        Ok(())
    }

    #[test]
    fn throttle_before_first_snapshot() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut s = Store::open(&d.path().join("db"), d.path())?;
        s.register_instance("a", "codex", "{}", None)?;
        let profile = s.bindings()?[0].profile;
        s.throttle_profile(profile, 300)?;
        assert_eq!(s.cooldown(profile)?, Some(300));
        assert!(s.usage_cache(profile)?.is_none());
        Ok(())
    }
    #[test]
    fn held_wait_survives_restart_and_duplicate_ticks_are_inert() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("db");
        let mut s = Store::open(&path, d.path())?;
        let id = s.claim_host_cycle("test", "one")?.0.id;
        let a = Admission {
            memory_digest: None,
            adapter: "codex".into(),
            model: "test".into(),
            base: "hash".into(),
            stage: None,
        };
        let b = Uuid::new_v4();
        s.quota_wait(id, b, &a, Some(300), "429", true)?;
        s.register_instance("a", "codex", "{}", None)?;
        let profile = s.bindings()?[0].profile;
        s.record_usage(profile, Some("{}"))?;
        s.throttle_profile(profile, 300)?;
        s.throttle_profile(profile, 200)?;
        assert_eq!(s.cooldown(profile)?, Some(300));
        let roots = [d.path().canonicalize()?];
        assert!(s.quota_pending(&roots)?);
        assert!(!s.quota_pending(&[d.path().join("unrelated")])?);
        assert!(s.quota_due(299)?.is_empty());
        assert!(s.quota_control(id, true)?);
        drop(s);
        let mut s = Store::open(&path, d.path())?;
        assert!(!s.quota_pending(&roots)?);
        assert!(s.quota_due(400)?.is_empty());
        assert!(s.quota_control(id, false)?);
        assert!(s.quota_pending(&roots)?);
        let wait = s.quota_due(300)?.pop().unwrap();
        s.quota_resume(&wait)?;
        assert!(s.quota_resume(&wait).is_err());
        s.quota_wait(id, b, &a, Some(600), "429", true)?;
        assert!(!s.quota_pending(&roots)?);
        assert!(s.quota_due(700)?.is_empty());
        s.cancel_host_cycle(id)?;
        assert!(s.quota_due(800)?.is_empty());
        Ok(())
    }
}
