//! Durable cycle boundaries. Only the owner of the profile runs recovery.
mod recovery;
use super::{Edge, Goal, State, Store, transitions};
use crate::patch;
use anyhow::{Context, Result, ensure};
use rusqlite::{TransactionBehavior, params};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub enum CycleError {
    Conflict,
    ApprovalRequired,
    Uncertain,
    NotActive,
}
impl std::fmt::Display for CycleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Conflict => "La huella o la base cambió desde la revisión",
            Self::ApprovalRequired => "Falta aprobar la propuesta exacta",
            Self::Uncertain => "Aplicación incierta. Revisa los archivos y usa cycle reconcile ID para el intento bloqueado",
            Self::NotActive => "El ciclo no está activo",
        })
    }
}
impl std::error::Error for CycleError {}

// Keep Git and filesystem scans outside both SQLite transactions and the
// host catalog lock. Only a durable claim can produce an executable patch.
pub struct PendingPatch {
    binding: String,
    root: PathBuf,
    id: i64,
    code: String,
    receipt: patch::Receipt,
}
pub struct CheckedPatch(PendingPatch, String);
pub struct ClaimedPatch(PendingPatch);
pub struct AppliedPatch {
    id: i64,
    root: PathBuf,
    digest: String,
}
impl PendingPatch {
    pub fn check(self) -> Result<CheckedPatch> {
        ensure!(
            super::identity::evidence(&self.root)? == self.binding,
            CycleError::Conflict
        );
        let expected = patch::expected(&self.root, &self.receipt).context(CycleError::Conflict)?;
        Ok(CheckedPatch(self, expected))
    }
}
impl ClaimedPatch {
    pub fn execute(self) -> Result<AppliedPatch> {
        let PendingPatch {
            root,
            id,
            receipt,
            binding,
            ..
        } = self.0;
        ensure!(
            super::identity::evidence(&root).context(CycleError::Uncertain)? == binding,
            CycleError::Uncertain
        );
        // apply checks the base again immediately before writing.
        patch::apply(&root, &receipt.result.diff, &receipt.base).context(CycleError::Uncertain)?;
        let snapshot = patch::snapshot(&root).context(CycleError::Uncertain)?;
        let digest = patch::base_digest(&root, &snapshot).context(CycleError::Uncertain)?;
        Ok(AppliedPatch { id, root, digest })
    }
}

impl Store {
    pub fn cycle_root(&self) -> Result<PathBuf> {
        super::identity::verified_root(&self.db, &self.project)
    }

    /// Retries must reach the original claim even if a CLI has since disappeared.
    pub fn has_cycle_key(&self, key: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM goals WHERE project=? AND kind='cycle' AND request_key=?)",
            params![self.project, key.trim()],
            |r| r.get(0),
        )?)
    }

    pub fn claim_host_cycle(&mut self, label: &str, key: &str) -> Result<(Goal, bool)> {
        self.claim_cycle_in_thread(label, key, None)
    }
    pub fn claim_cycle_in_thread(
        &mut self,
        label: &str,
        key: &str,
        thread: Option<Uuid>,
    ) -> Result<(Goal, bool)> {
        self.create(
            &format!("host-v1:{label}"),
            Some(key),
            "cycle",
            State::Running,
            thread,
        )
    }
    /// Only the host can arm the barrier. A progress string cannot trigger it.
    pub fn cycle_label(&self, id: i64, state: State) -> Result<String> {
        Ok(self.db.query_row("SELECT substr(objective,9) FROM goals WHERE project=? AND id=? AND state=? AND kind='cycle' AND objective LIKE 'host-v1:%'",params![self.project,id,state.name()],|r|r.get(0)).map_err(|_|CycleError::NotActive)?)
    }
    pub fn delegation_policy(&self) -> Result<String> {
        self.cycle_root()?;
        Ok(self.db.query_row(
            "SELECT COALESCE((SELECT mode FROM delegation_policy WHERE project=?),'manual')",
            [&self.project],
            |r| r.get(0),
        )?)
    }
    pub fn set_delegation_policy(&self, mode: &str) -> Result<()> {
        self.cycle_root()?;
        ensure!(
            matches!(mode, "auto" | "manual" | "propose" | "adaptive"),
            "Política inválida"
        );
        self.db.execute(
            "INSERT OR REPLACE INTO delegation_policy(project,mode) VALUES(?,?)",
            params![self.project, mode],
        )?;
        Ok(())
    }
    /// The worker waits for the transaction to commit before contacting a provider.
    pub fn goal_boundary(
        &mut self,
        id: i64,
        step: &crate::cycle::GoalBoundary,
        changed: bool,
    ) -> Result<bool> {
        self.cycle_label(id, State::Running)?;
        let tx = self.db.transaction()?;
        let pause = Self::goal_boundary_in(&tx, &self.project, id, step, changed)?;
        tx.commit()?;
        Ok(pause)
    }

    pub(super) fn goal_boundary_in(
        tx: &rusqlite::Transaction<'_>,
        project: &str,
        id: i64,
        step: &crate::cycle::GoalBoundary,
        changed: bool,
    ) -> Result<bool> {
        use crate::cycle::GoalBoundary::*;
        use rusqlite::OptionalExtension;
        let previous: Option<String> = tx
            .query_row(
                "SELECT phase FROM cycle_checkpoints WHERE goal=?",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        let phase = previous.as_deref().unwrap_or("");
        let ready = matches!(phase, "ready" | "ready_requested" | "working" | "requested");
        let (next, msg) = match step {
            Stalled if ready || phase == "goal_sent" => (
                "stalled",
                format!(
                    "Objetivo sin progreso · propuesta o diagnóstico repetido · /goal clear {id}"
                ),
            ),
            Wave(_) | Diagnose
                if ready && (changed || matches!(phase, "requested" | "ready_requested")) =>
            {
                (
                    "split",
                    format!("Pausa antes del envío · /goal resume {id}"),
                )
            }
            _ if changed => anyhow::bail!(CycleError::Conflict),
            RetryPlan if phase=="planning" => ("planning","Corrección de formato del plan autorizada".into()),
            Plan if phase.is_empty() => ("planning", "Planificación autorizada".into()),
            Plan if phase == "requested" => (
                "planning_requested",
                "Planificación autorizada · pausa tras el plan".into(),
            ),
            Wave(ids) if ready => ("executing", format!("Grupo autorizado {ids:?}")),
            Diagnose if ready || phase == "goal_sent" => {
                ("diagnosing", "Diagnóstico autorizado".into())
            }
            Repair(i) if phase == "diagnosing" || (ready && tx.prepare("SELECT 1 FROM cycle_checkpoints WHERE goal=? AND json_type(payload,'$.pending.Repair')='array'")?.exists([id])?) => {
                ("repairing", format!("Corrección autorizada · tarea {i}"))
            }
            Repair(i) if phase == "diagnosing_requested" => (
                "repairing_requested",
                format!("Corrección autorizada · tarea {i} · pausa pendiente"),
            ),
            _ => anyhow::bail!(CycleError::NotActive),
        };
        tx.execute("INSERT INTO cycle_checkpoints(goal,phase) VALUES(?,?) ON CONFLICT(goal) DO UPDATE SET phase=excluded.phase",params![id,next])?;
        let pause = matches!(next, "split" | "stalled");
        if pause {
            transitions::transition(tx, project, id, State::Running, State::Paused, &msg)?;
        } else {
            transitions::record(tx, project, id, State::Running, &msg)?;
        }
        Ok(pause)
    }
    pub fn stage_goal(
        &mut self,
        id: i64,
        point: &crate::subtasks::Stage,
        hold: bool,
    ) -> Result<bool> {
        self.stage_inner(id, point, hold, "ready")
    }
    pub fn stage_cycle(
        &mut self,
        id: i64,
        point: &crate::subtasks::Stage,
        hold: bool,
    ) -> Result<bool> {
        self.stage_inner(id, point, hold, "working")
    }
    fn stage_inner(
        &mut self,
        id: i64,
        point: &crate::subtasks::Stage,
        hold: bool,
        active: &str,
    ) -> Result<bool> {
        self.cycle_label(id, State::Running)?;
        let tx = self.db.transaction()?;
        let pause = hold
            || tx
                .prepare("SELECT 1 FROM cycle_checkpoints WHERE goal=? AND (phase='requested' OR phase GLOB '*_requested')")?
                .exists([id])?;
        tx.execute(
            "INSERT OR REPLACE INTO cycle_checkpoints(goal,phase,payload) VALUES(?,?,?)",
            params![
                id,
                if pause { "split" } else { active },
                serde_json::to_string(point)?
            ],
        )?;
        let msg = format!(
            "Subtareas completadas {:?} de {}",
            point.completed,
            point.plan.tasks.len()
        );
        if pause {
            transitions::transition(
                &tx,
                &self.project,
                id,
                State::Running,
                State::Paused,
                &format!("{msg} · pendiente de cycle continue"),
            )?;
        } else {
            transitions::record(&tx, &self.project, id, State::Running, &msg)?;
        }
        tx.commit()?;
        Ok(pause)
    }
    pub fn staged_cycle(&self, id: i64) -> Result<crate::subtasks::Stage> {
        self.cycle_label(id, State::Paused)?;
        let data: String = self
            .db
            .query_row(
                "SELECT payload FROM cycle_checkpoints WHERE goal=? AND phase='split'",
                [id],
                |r| r.get(0),
            )
            .map_err(|_| CycleError::NotActive)?;
        Ok(serde_json::from_str(&data)?)
    }
    // Autonomous workers request a new boundary before each provider dispatch.
    // Fixed cycles lack this fence and must keep their non-replayable phase.
    pub fn continue_cycle(&mut self, id: i64, autonomous: bool) -> Result<()> {
        let tx = self.db.transaction()?;
        ensure!(
            tx.execute(
                "UPDATE cycle_checkpoints SET phase=? WHERE goal=? AND phase='split'",
                params![if autonomous { "ready" } else { "working" }, id]
            )? == 1,
            CycleError::NotActive
        );
        transitions::transition(
            &tx,
            &self.project,
            id,
            State::Paused,
            State::Running,
            "Reparto autorizado",
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn pause_before_review(&mut self, id: i64) -> Result<()> {
        self.cycle_label(id, State::Running)?;
        let tx = self.db.transaction()?;
        ensure!(
            tx.execute(
                "INSERT INTO cycle_checkpoints(goal,phase) VALUES(?,'requested') ON CONFLICT(goal) DO UPDATE SET phase=CASE WHEN phase='working' THEN 'requested' ELSE phase||'_requested' END WHERE phase IN ('working','ready','planning','executing','diagnosing','repairing')",
                [id]
            )? == 1,
            CycleError::NotActive
        );
        transitions::record(
            &tx,
            &self.project,
            id,
            State::Running,
            "Pausa solicitada antes de revisar",
        )?;
        tx.commit()?;
        Ok(())
    }
    /// If pause arrived while tests ran, retain the exact plan and edits.
    /// On resume the worker must rebuild the evidence before requesting review.
    pub fn verified_goal(
        &mut self,
        id: i64,
        point: &crate::cycle::Checkpoint,
        changed: bool,
    ) -> Result<bool> {
        self.cycle_label(id, State::Running)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let pause = Self::verified_goal_in(&tx, &self.project, id, point, changed)?;
        tx.commit()?;
        Ok(pause)
    }

    pub(super) fn verified_goal_in(
        tx: &rusqlite::Transaction<'_>,
        project: &str,
        id: i64,
        point: &crate::cycle::Checkpoint,
        changed: bool,
    ) -> Result<bool> {
        let phase: String = tx.query_row(
            "SELECT phase FROM cycle_checkpoints WHERE goal=? AND payload IS NOT NULL",
            [id],
            |r| r.get(0),
        )?;
        ensure!(
            matches!(
                phase.as_str(),
                "working" | "requested" | "ready" | "ready_requested"
            ),
            CycleError::NotActive
        );
        if !changed && matches!(phase.as_str(), "working" | "ready") {
            Self::write_verification(tx, project, id, point, false, "goal_sent")?;
            return Ok(false);
        }
        ensure!(
            tx.execute(
                "UPDATE cycle_checkpoints SET phase='split' WHERE goal=? AND phase=?",
                params![id, phase]
            )? == 1,
            CycleError::NotActive
        );
        transitions::transition(
            tx,
            project,
            id,
            State::Running,
            State::Paused,
            "Objetivo pausado antes de revisar · /goal resume volverá a verificar",
        )?;
        Ok(true)
    }

    pub fn verified_cycle(
        &mut self,
        id: i64,
        point: &crate::cycle::Checkpoint,
        changed: bool,
    ) -> Result<bool> {
        self.cycle_label(id, State::Running)?;
        let tx = self.db.transaction()?;
        let pause = changed
            || tx
                .prepare("SELECT 1 FROM cycle_checkpoints WHERE goal=? AND phase='requested'")?
                .exists([id])?;
        Self::write_verification(&tx, &self.project, id, point, pause, "sent")?;
        tx.commit()?;
        Ok(pause)
    }
    fn write_verification(
        tx: &rusqlite::Transaction<'_>,
        project: &str,
        id: i64,
        point: &crate::cycle::Checkpoint,
        pause: bool,
        sent: &str,
    ) -> Result<()> {
        tx.execute(
            "INSERT OR REPLACE INTO cycle_checkpoints(goal,phase,payload) VALUES(?,?,?)",
            params![
                id,
                if pause { "paused" } else { sent },
                serde_json::to_string(point)?
            ],
        )?;
        if pause {
            transitions::transition(
                tx,
                project,
                id,
                State::Running,
                State::Paused,
                "Parche verificado. Pendiente de coordinador",
            )?;
        } else {
            transitions::record(
                tx,
                project,
                id,
                State::Running,
                "Parche verificado. Revisión autorizada",
            )?;
        }
        Ok(())
    }
    pub fn paused_cycle(&self, id: i64) -> Result<crate::cycle::Checkpoint> {
        self.cycle_label(id, State::Paused)?;
        let data: String = self.db.query_row(
            "SELECT payload FROM cycle_checkpoints WHERE goal=? AND phase='paused'",
            [id],
            |r| r.get(0),
        )?;
        Ok(serde_json::from_str(&data)?)
    }
    pub fn resume_review(&mut self, id: i64, target: &str) -> Result<()> {
        let tx = self.db.transaction()?;
        ensure!(
            tx.execute(
                "UPDATE cycle_checkpoints SET phase='sent' WHERE goal=? AND phase='paused'",
                [id]
            )? == 1,
            CycleError::NotActive
        );
        transitions::transition(
            &tx,
            &self.project,
            id,
            State::Paused,
            State::Running,
            &format!("Nuevo coordinador · {target} · revisión autorizada"),
        )?;
        tx.commit()?;
        Ok(())
    }
    /// Includes the unexpired slice of a crashed worker. Older checkpoints
    /// start at zero because they did not journal time.
    pub fn cycle_charge(&self, id: i64) -> Result<u64> {
        Ok(self.db.query_row(
            "SELECT COALESCE(t.charged_ms,0) FROM goals g LEFT JOIN cycle_time t ON g.id=t.goal
            WHERE g.id=? AND g.project=? AND g.kind='cycle' AND g.state='running'",
            params![id, self.project],
            |r| r.get(0),
        )?)
    }

    /// The caller holds the profile lease and the active worker identity.
    /// A clean stop may return the unused part of the latest reservation.
    pub fn set_cycle_charge(&mut self, id: i64, ms: u64) -> Result<()> {
        ensure!(self.db.execute("INSERT INTO cycle_time(goal,charged_ms)
            SELECT id,? FROM goals WHERE id=? AND project=? AND kind='cycle' AND state IN ('running','paused')
            ON CONFLICT(goal) DO UPDATE SET charged_ms=excluded.charged_ms",
            params![ms,id,self.project])?==1, CycleError::NotActive);
        Ok(())
    }

    pub fn cycle_progress(&mut self, id: i64, detail: &str) -> Result<()> {
        let tx = self.db.transaction()?;
        transitions::record(&tx, &self.project, id, State::Running, detail)?;
        tx.commit()?;
        Ok(())
    }
    pub fn finish_host_cycle(
        &mut self,
        id: i64,
        result: Result<(String, Vec<Edge>)>,
    ) -> Result<()> {
        match result {
            Ok((detail, edges)) => self.finish(id, "cycle", State::Review, &detail, &edges),
            Err(error) => self.finish(id, "cycle", State::Failed, &format!("{error:#}"), &[]),
        }
    }
    pub fn cancel_host_cycle(&mut self, id: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        if tx.prepare("SELECT 1 FROM goals WHERE project=? AND id=? AND kind='cycle' AND state='paused' AND id IN (SELECT goal FROM cycle_checkpoints WHERE phase IN ('paused','split','blocked','stalled','quota','quota_hold'))")?.exists(params![self.project,id])? {
            transitions::transition(&tx,&self.project,id,State::Paused,State::Cancelled,"Cancelado por el usuario")?;
            tx.commit()?; return Ok(())
        }
        ensure!(tx.prepare("SELECT 1 FROM goals WHERE project=? AND id=? AND kind='cycle' AND state='running' AND objective LIKE 'host-v1:%'")?.exists(params![self.project,id])?,CycleError::NotActive);
        transitions::transition(
            &tx,
            &self.project,
            id,
            State::Running,
            State::Cancelled,
            "Cancelado por el usuario",
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn approve_receipt(&mut self, id: i64, code: &str) -> Result<()> {
        self.cycle_root()?;
        let salt = self.approval_salt()?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (state, detail) = Self::review_row(&tx, &self.project, id)?;
        ensure!(state == State::Review, CycleError::NotActive);
        ensure!(
            patch::token(id, &detail, &salt)? == code,
            CycleError::Conflict
        );
        ensure!(
            !tx.prepare("SELECT 1 FROM cycle_intents WHERE goal=? AND expected IS NOT NULL")?
                .exists([id])?,
            CycleError::Uncertain
        );
        if tx.execute(
            "INSERT INTO cycle_intents(goal,token) VALUES(?,?) ON CONFLICT(goal) DO NOTHING",
            params![id, code],
        )? == 1
        {
            transitions::record(
                &tx,
                &self.project,
                id,
                State::Review,
                "Aprobación registrada",
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn pending_patch(&self, id: i64, code: &str) -> Result<PendingPatch> {
        let (root, binding) = super::identity::verified_checkout(&self.db, &self.project)?;
        let (state, detail) = self.cycle_review(id)?;
        ensure!(state == State::Review, CycleError::NotActive);
        ensure!(
            patch::token(id, &detail, &self.approval_salt()?)? == code,
            CycleError::Conflict
        );
        ensure!(
            self.db
                .prepare("SELECT 1 FROM cycle_intents WHERE goal=? AND token=?")?
                .exists(params![id, code])?,
            CycleError::ApprovalRequired
        );
        Ok(PendingPatch {
            root,
            binding,
            id,
            code: code.into(),
            receipt: serde_json::from_str(&detail)?,
        })
    }

    pub fn claim_patch(&mut self, checked: CheckedPatch) -> Result<ClaimedPatch> {
        let CheckedPatch(pending, expected) = checked;
        let id = pending.id;
        let code = &pending.code;
        let (root, binding) = super::identity::verified_checkout(&self.db, &self.project)?;
        ensure!(
            root == pending.root && binding == pending.binding,
            CycleError::Conflict
        );
        let salt = self.approval_salt()?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (state, detail) = Self::review_row(&tx, &self.project, id)?;
        ensure!(state == State::Review, CycleError::NotActive);
        ensure!(
            patch::token(id, &detail, &salt)? == *code,
            CycleError::Conflict
        );
        ensure!(!tx.prepare("SELECT 1 FROM cycle_intents WHERE expected IS NOT NULL AND goal IN (SELECT id FROM goals WHERE project=?)")?.exists([&self.project])?,CycleError::Uncertain);
        ensure!(
            tx.execute(
                "UPDATE cycle_intents SET expected=? WHERE goal=? AND token=? AND expected IS NULL",
                params![expected, id, code]
            )? == 1,
            CycleError::Uncertain
        );
        transitions::record(&tx, &self.project, id, State::Review, "Aplicación iniciada")?;
        tx.commit()?;
        Ok(ClaimedPatch(pending))
    }

    pub fn apply_receipt(&mut self, id: i64, code: &str) -> Result<()> {
        let checked = self.pending_patch(id, code)?.check()?;
        let claimed = self.claim_patch(checked)?;
        let result = claimed
            .execute()
            .and_then(|applied| self.finish_patch(applied));
        if result.is_err() {
            let observed = self.patch_intent(id)?.inspect().ok();
            self.recover_attempt(id, observed)?;
            return self.recovery_result(id);
        }
        result
    }

    pub fn recovery_result(&self, id: i64) -> Result<()> {
        match self.cycle_review(id)?.0 {
            State::Applied => Ok(()),
            State::Review if !self.goal_status(id)?.applying => Err(CycleError::Conflict.into()),
            _ => Err(CycleError::Uncertain.into()),
        }
    }

    pub fn finish_patch(&mut self, applied: AppliedPatch) -> Result<()> {
        self.record_applied(applied).context(CycleError::Uncertain)
    }

    fn record_applied(&mut self, applied: AppliedPatch) -> Result<()> {
        let AppliedPatch { id, root, digest } = applied;
        ensure!(self.cycle_root()? == root, CycleError::Uncertain);
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let expected: String = tx.query_row(
            "SELECT expected FROM cycle_intents WHERE goal=?",
            [id],
            |r| r.get(0),
        )?;
        ensure!(digest == expected, CycleError::Uncertain);
        transitions::transition(
            &tx,
            &self.project,
            id,
            State::Review,
            State::Applied,
            "Aplicación verificada",
        )?;
        tx.execute("DELETE FROM cycle_intents WHERE goal=?", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Called once under the exclusive host lease. Never replay a worker or patch.
    pub fn recover_host_cycles(&mut self) -> Result<()> {
        let previous = std::mem::take(&mut self.project);
        let result = self.recover_catalog();
        self.project = previous;
        result
    }

    fn recover_catalog(&mut self) -> Result<()> {
        let rows=self.db.prepare("SELECT project,id,state FROM goals WHERE kind='cycle' AND
            ((state='running' AND objective LIKE 'host-v1:%') OR
            (state='review' AND id IN (SELECT goal FROM cycle_intents WHERE expected IS NOT NULL)))")?
            .query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (project, id, state) in rows {
            match super::identity::verified_root(&self.db, &project) {
                Ok(_) => self.project = project,
                Err(e) if e.is::<super::ProjectIdentityConflict>() => continue,
                Err(e) => return Err(e),
            }
            if state == "running" {
                use rusqlite::OptionalExtension;
                let phase: Option<String> = self
                    .db
                    .query_row(
                        "SELECT phase FROM cycle_checkpoints WHERE goal=?",
                        [id],
                        |r| r.get(0),
                    )
                    .optional()?;
                let phase = phase.as_deref().unwrap_or("");
                // Legacy 'working' has no pre-dispatch fence. Never replay it.
                let recovery = match phase.strip_suffix("_requested").unwrap_or(phase) {
                    "sent" => Some((
                        "review_uncertain",
                        "Revisión incierta tras interrupción. No se repite el envío".into(),
                    )),
                    "ready" => Some((
                        "split",
                        format!("Interrupción recuperada · /goal resume {id}"),
                    )),
                    "planning" | "executing" | "diagnosing" | "repairing" | "goal_sent" => Some((
                        "blocked",
                        format!("Envío incierto ({phase}) · no se repite · /goal clear {id}"),
                    )),
                    _ => None,
                };
                if let Some((next, detail)) = recovery {
                    let tx = self.db.transaction()?;
                    tx.execute(
                        "UPDATE cycle_checkpoints SET phase=? WHERE goal=?",
                        params![next, id],
                    )?;
                    let state = if next == "review_uncertain" {
                        State::Failed
                    } else {
                        State::Paused
                    };
                    transitions::transition(
                        &tx,
                        &self.project,
                        id,
                        State::Running,
                        state,
                        &detail,
                    )?;
                    if state == State::Failed {
                        super::graph::index_failures(&tx, Some(id))?;
                    }
                    tx.commit()?;
                    continue;
                }
                let reason = "Host interrumpido. No se repite la ejecución";
                self.finish_host_cycle(id, Err(anyhow::anyhow!(reason)))?;
            } else {
                self.recover_patch(id)?;
            }
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{
        cycle::Proposal,
        patch::{Receipt, Sources},
    };
    use std::{fs, path::Path};

    fn approved(root: &Path) -> Result<(Store, i64, String, Receipt)> {
        let mut store = Store::open(&root.join("db"), root)?;
        let old = Sources::from([
            ("a.py".into(), "a=1\n".into()),
            ("b.py".into(), "b=1\n".into()),
        ]);
        let new = Sources::from([
            ("a.py".into(), "a=2\n".into()),
            ("b.py".into(), "b=2\n".into()),
        ]);
        patch::materialize(root, &old)?;
        let receipt = Receipt {
            scope: vec![],
            task: "two".into(),
            base: patch::base_digest(root, &old)?,
            result: Proposal {
                plan: String::new(),
                review: "ok".into(),
                evidence: String::new(),
                attempt: 1,
                diff: patch::diff(&old, &new)?,
            },
        };
        let detail = serde_json::to_string(&receipt)?;
        let (g, _) = store.run_cycle("two", "k", |_| Ok((detail.clone(), vec![])))?;
        let token = patch::token(g.id, &detail, &store.approval_salt()?)?;
        store.approve_receipt(g.id, &token)?;
        Ok((store, g.id, token, receipt))
    }
    #[test]
    fn claimed_patch_cannot_follow_a_replaced_checkout() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("repo");
        fs::create_dir(&root)?;
        let (mut store, id, code, _) = approved(&root)?;
        let checked = store.pending_patch(id, &code)?.check()?;
        let claimed = store.claim_patch(checked)?;
        let saved = dir.path().join("moved");
        fs::rename(&root, &saved)?;
        fs::create_dir(&root)?;
        for name in ["a.py", "b.py"] {
            fs::copy(saved.join(name), root.join(name))?;
        }
        assert!(claimed.execute().is_err());
        assert_eq!(fs::read_to_string(root.join("a.py"))?, "a=1\n");
        assert_eq!(fs::read_to_string(root.join("b.py"))?, "b=1\n");
        Ok(())
    }

    fn intent(root: &Path) -> Result<(i64, String, Receipt)> {
        let (mut store, id, token, receipt) = approved(root)?;
        let checked = store.pending_patch(id, &token)?.check()?;
        store.claim_patch(checked)?;
        Ok((id, token, receipt))
    }
    #[test]
    fn rebind_preserves_only_verified_claims_across_restart() -> Result<()> {
        for (value, damaged) in [(1, false), (2, false), (1, true)] {
            let dir = tempfile::tempdir()?;
            let root = dir.path().join("repo");
            fs::create_dir(&root)?;
            let (mut store, id, old, mut receipt) = approved(&root)?;
            let checked = store.pending_patch(id, &old)?.check()?;
            store.claim_patch(checked)?;
            let project = store.project_id().parse()?;
            if damaged {
                receipt.task = "substituted".into();
                store.db.execute(
                    "UPDATE events SET detail=? WHERE goal=? AND seq=(SELECT MIN(seq) FROM events WHERE goal=? AND state='review')",
                    params![serde_json::to_string(&receipt)?, id, id],
                )?;
            }
            drop(store);
            let saved = dir.path().join("saved");
            fs::rename(&root, &saved)?;
            fs::create_dir(&root)?;
            for name in ["a", "b"] {
                fs::write(root.join(format!("{name}.py")), format!("{name}={value}\n"))?;
            }
            let db = saved.join("db");
            let mut store = Store::open_catalog(&db)?;
            store.resolve_project(project, &root, crate::ProjectDecision::Bind)?;
            assert!(store.pending_patch(id, &old).is_err());
            drop(store);
            let mut store = Store::open_catalog(&db)?;
            store.recover_host_cycles()?;
            assert!(store.select_project(project)?);
            let status = store.goal_status(id)?;
            assert_eq!(
                status.state,
                if value == 2 {
                    State::Applied
                } else {
                    State::Review
                }
            );
            assert_eq!(status.receipt_unavailable, damaged);
            assert_eq!(status.applying, damaged);
            assert!(store.approve_receipt(id, &old).is_err());
            if value == 1 && !damaged {
                let fresh = patch::token(
                    id,
                    &serde_json::to_string(&receipt)?,
                    &store.approval_salt()?,
                )?;
                assert!(store.pending_patch(id, &fresh).is_err());
                store.approve_receipt(id, &fresh)?;
            }
            assert_eq!(
                fs::read_to_string(root.join("a.py"))?,
                format!("a={value}\n")
            );
        }
        Ok(())
    }

    #[test]
    fn rejected_during_check_cannot_be_claimed() -> Result<()> {
        let d = tempfile::tempdir()?;
        let (mut store, id, token, _) = approved(d.path())?;
        let pending = store.pending_patch(id, &token)?;
        store.decide_cycle(id, false, |_| Ok(()))?;
        assert!(store.claim_patch(pending.check()?).is_err());
        assert_eq!(store.cycle_review(id)?.0, State::Rejected);
        assert_eq!(fs::read_to_string(d.path().join("a.py"))?, "a=1\n");
        Ok(())
    }
    #[test]
    fn edit_after_claim_stops_apply_without_overwriting_files() -> Result<()> {
        let d = tempfile::tempdir()?;
        let (mut store, id, token, _) = approved(d.path())?;
        let checked = store.pending_patch(id, &token)?.check()?;
        let claimed = store.claim_patch(checked)?;
        fs::write(d.path().join("a.py"), "local")?;
        assert!(claimed.execute().is_err());
        assert_eq!(fs::read_to_string(d.path().join("a.py"))?, "local");
        assert_eq!(fs::read_to_string(d.path().join("b.py"))?, "b=1\n");
        assert_eq!(store.cycle_review(id)?.0, State::Review);
        Ok(())
    }
    fn reopen(root: &Path) -> Result<Store> {
        let mut store = Store::open(&root.join("db"), root)?;
        let project = store.project_id().parse()?;
        store.recover_host_cycles()?;
        assert!(store.select_project(project)?);
        Ok(store)
    }

    #[test]
    fn delegation_policy_is_project_local_and_manual_by_default() -> Result<()> {
        let a = tempfile::tempdir()?;
        let b = tempfile::tempdir()?;
        let db = a.path().join("db");
        let store = Store::open(&db, a.path())?;
        assert_eq!(store.delegation_policy()?, "manual");
        store.set_delegation_policy("auto")?;
        assert_eq!(store.delegation_policy()?, "auto");
        store.set_delegation_policy("adaptive")?;
        assert!(store.set_delegation_policy("unknown").is_err());
        drop(store);
        assert_eq!(Store::open(&db, b.path())?.delegation_policy()?, "manual");
        assert_eq!(Store::open(&db, a.path())?.delegation_policy()?, "adaptive");
        Ok(())
    }

    #[test]
    fn pause_during_goal_checks_keeps_stage_not_approval() -> Result<()> {
        use crate::subtasks::{Plan, Stage, Task};
        let d = tempfile::tempdir()?;
        let mut store = reopen(d.path())?;
        let thread = store.new_thread("paused cycle".into(), None)?;
        let (goal, _) = store.claim_cycle_in_thread("test", "pause", Some(thread))?;
        let id = goal.id;
        let stage = Stage {
            writers: Default::default(),
            retries: vec![],
            memory_digest: None,
            pending: None,
            base: "base".into(),
            completed: vec![0],
            edits: vec![],
            rejections: vec![],
            last_failure: Some("failure".into()),
            repairs: vec!["fingerprint".into()],
            plan: Plan {
                checks: vec![],
                reason: "test".into(),
                tasks: vec![Task {
                    task: "edit".into(),
                    slot: 0,
                    files: vec!["x.rs".into()],
                    after: vec![],
                }],
            },
        };
        assert!(!store.stage_goal(id, &stage, false)?);
        drop(store);
        drop(reopen(d.path())?);
        let mut store = reopen(d.path())?;
        assert_eq!(store.goal_status(id)?.state, State::Paused);
        assert!(store.delete_thread(thread).is_err());
        assert!(
            store
                .chat_append(thread, &crate::chat::Body::Archive)
                .is_err()
        );
        assert_eq!(store.thread_cycle(thread)?, Some(id));
        let saved = store.staged_cycle(id)?;
        assert_eq!(saved.completed, [0]);
        assert_eq!(saved.last_failure.as_deref(), Some("failure"));
        store.continue_cycle(id, true)?;
        // Crash before the worker can request its dispatch boundary.
        drop(store);
        let mut store = reopen(d.path())?;
        assert_eq!(store.staged_cycle(id)?.completed, saved.completed);
        store.continue_cycle(id, true)?;
        assert!(!store.stage_goal(id, &saved, false)?);
        store.pause_before_review(id)?;
        let point = crate::cycle::Checkpoint {
            worker: "codex".into(),
            edges: vec![],
            receipt: Receipt {
                scope: vec![],
                base: "base".into(),
                task: "test".into(),
                result: Proposal {
                    plan: "plan".into(),
                    review: String::new(),
                    evidence: "ok".into(),
                    diff: "diff".into(),
                    attempt: 2,
                },
            },
        };
        assert!(store.verified_goal(id, &point, false)?);
        drop(store);
        let mut store = reopen(d.path())?;
        assert_eq!(store.staged_cycle(id)?.repairs, ["fingerprint"]);
        assert!(store.paused_cycle(id).is_err());
        assert!(store.approve_receipt(id, "fake").is_err());
        store.continue_cycle(id, true)?;
        assert!(!store.verified_goal(id, &point, false)?);
        assert!(store.verified_goal(id, &point, false).is_err());
        drop(store);
        let store = reopen(d.path())?;
        assert!(store.staged_cycle(id).is_err());
        assert_eq!(
            store.db.query_row(
                "SELECT phase FROM cycle_checkpoints WHERE goal=?",
                [id],
                |row| row.get::<_, String>(0)
            )?,
            "blocked"
        );
        Ok(())
    }

    #[test]
    fn checkpoint_fences_uncertain_review_and_generic_resume() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        let mut store = reopen(root)?;
        let (goal, _) = store.claim_host_cycle("test", "unique")?;
        let id = goal.id;
        let point = crate::cycle::Checkpoint {
            worker: "codex".into(),
            edges: vec![],
            receipt: Receipt {
                scope: vec![],
                task: "test".into(),
                base: "base".into(),
                result: Proposal {
                    plan: "plan".into(),
                    review: String::new(),
                    evidence: "ok".into(),
                    diff: "diff".into(),
                    attempt: 1,
                },
            },
        };
        assert!(store.verified_cycle(id, &point, true)?);
        assert!(store.change(id, crate::store::Transition::Resume).is_err());
        assert!(store.approve_receipt(id, "fake").is_err());
        store.resume_review(id, "claude/sonnet")?;
        assert!(store.pause_before_review(id).is_err());
        drop(store);
        for _ in 0..2 {
            let mut store = reopen(root)?;
            assert!(!store.claim_host_cycle("test", "unique")?.1);
            assert!(store.resume_review(id, "claude/sonnet").is_err());
            assert!(store.paused_cycle(id).is_err());
            let events = store.history(id)?;
            assert_eq!(events.iter().filter(|e| e.state == "failed").count(), 1);
            assert!(events.last().unwrap().detail.contains("incierta"));
        }
        Ok(())
    }

    #[test]
    fn recovery_isolates_a_damaged_receipt_and_keeps_other_projects_live() -> Result<()> {
        for damage in ["{", "valid_but_changed"] {
            let a = tempfile::tempdir()?;
            let b = tempfile::tempdir()?;
            let (mut store, id, token, mut receipt) = approved(a.path())?;
            let checked = store.pending_patch(id, &token)?.check()?;
            store.claim_patch(checked)?;
            let project_a = store.project_id().parse()?;
            let project_b = store.register_project(b.path())?;
            assert!(store.select_project(project_b)?);
            let other = store.claim_host_cycle("test", "interrupted")?.0.id;
            receipt.task = "changed".into();
            let bad = if damage == "{" {
                damage.into()
            } else {
                serde_json::to_string(&receipt)?
            };
            store.db.execute("UPDATE events SET detail=? WHERE goal=? AND seq=(SELECT MIN(seq) FROM events WHERE goal=? AND state='review')",params![bad,id,id])?;
            drop(store);
            for _ in 0..2 {
                let mut s = Store::open_catalog(&a.path().join("db"))?;
                assert!(s.select_project(project_b)?);
                s.recover_host_cycles()?;
                assert_eq!(s.project_id(), project_b.to_string());
                assert_eq!(s.goal_status(other)?.state, State::Failed);
                s.add("still works", None)?;
                assert!(s.select_project(project_a)?);
                let status = s.goal_status(id)?;
                assert!(status.uncertain && status.applying);
                assert!(s.patch_intent(id).is_err());
                assert!(s.apply_receipt(id, &token).is_err());
                assert_eq!(
                    s.history(id)?
                        .iter()
                        .filter(|e| e.detail == "receipt_unavailable")
                        .count(),
                    1
                );
                assert_eq!(fs::read_to_string(a.path().join("a.py"))?, "a=1\n");
            }
        }
        Ok(())
    }

    #[test]
    fn recovery_propagates_database_failure_and_preserves_intent() -> Result<()> {
        let d = tempfile::tempdir()?;
        let (mut store, id, token, _) = approved(d.path())?;
        let checked = store.pending_patch(id, &token)?.check()?;
        store.claim_patch(checked)?;
        store.db.execute_batch(
            "CREATE TEMP TRIGGER fail_event BEFORE INSERT ON events
            BEGIN SELECT RAISE(ABORT,'storage unavailable'); END;",
        )?;
        let error = store.recover_host_cycles().unwrap_err();
        assert!(error.is::<rusqlite::Error>());
        assert!(store.goal_status(id)?.applying);
        store.db.execute_batch("DROP TRIGGER fail_event")?;
        store.recover_host_cycles()?;
        assert!(!store.goal_status(id)?.applying);
        Ok(())
    }

    #[test]
    fn crash_after_git_before_commit_is_reconciled_once() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        let (id, token, receipt) = intent(root)?;
        patch::apply(root, &receipt.result.diff, &receipt.base)?;
        let mut store = reopen(root)?;
        assert_eq!(store.cycle_review(id)?.0, State::Applied);
        assert!(store.apply_receipt(id, &token).is_err());
        drop(store);
        assert_eq!(
            reopen(root)?
                .history(id)?
                .iter()
                .filter(|e| e.state == "applied")
                .count(),
            1
        );
        Ok(())
    }

    #[test]
    fn unchanged_tree_revokes_approval_without_replaying() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        let (id, token, _) = intent(root)?;
        let mut s = reopen(root)?;
        let status = s.goal_status(id)?;
        assert_eq!(status.state, State::Review);
        assert!(!status.approved && !status.applying && !status.uncertain);
        assert!(s.apply_receipt(id, &token).is_err());
        assert_eq!(fs::read_to_string(root.join("a.py"))?, "a=1\n");
        s.approve_receipt(id, &token)?;
        s.apply_receipt(id, &token)?;
        assert_eq!(reopen(root)?.cycle_review(id)?.0, State::Applied);
        Ok(())
    }

    #[test]
    fn recovery_rolls_back_on_event_failure_and_rechecks_project() -> Result<()> {
        let d = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        let root = d.path();
        let (id, _, _) = intent(root)?;
        fs::write(root.join("a.py"), "local=1\n")?;
        let mut s = reopen(root)?;
        let original = s.project_id().parse()?;
        let check = s.patch_intent(id)?.inspect()?;
        let code = check.confirmation()?;
        let foreign = s.register_project(other.path())?;
        assert!(s.select_project(foreign)?);
        assert!(s.confirm_recovery(check, &code).is_err());
        assert!(s.select_project(original)?);
        s.db.execute_batch("CREATE TEMP TRIGGER fail_resolution BEFORE INSERT ON events WHEN NEW.state='rejected' BEGIN SELECT RAISE(IGNORE); END;")?;
        let check = s.patch_intent(id)?.inspect()?;
        assert!(s.confirm_recovery(check, &code).is_err());
        assert!(s.goal_status(id)?.uncertain);
        s.db.execute_batch("DROP TRIGGER fail_resolution")?;
        let check = s.patch_intent(id)?.inspect()?;
        assert_eq!(s.confirm_recovery(check, &code)?, State::Rejected);
        assert!(!s.goal_status(id)?.applying);
        assert!(s.patch_intent(id).is_err());
        assert_eq!(reopen(root)?.cycle_review(id)?.0, State::Rejected);
        Ok(())
    }

    #[test]
    fn partial_patch_remains_blocked_until_verified() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        let (id, token, _) = intent(root)?;
        fs::write(root.join("a.py"), "a=2\n")?;
        for _ in 0..2 {
            let mut store = reopen(root)?;
            assert_eq!(store.cycle_review(id)?.0, State::Review);
            assert!(store.apply_receipt(id, &token).is_err());
            assert!(store.decide_cycle(id, false, |_| Ok(())).is_err());
            assert_eq!(
                store
                    .history(id)?
                    .iter()
                    .filter(|e| e.detail == "operation_uncertain")
                    .count(),
                1
            );
            assert_eq!(fs::read_to_string(root.join("b.py"))?, "b=1\n");
        }
        fs::write(root.join("b.py"), "b=2\n")?;
        assert_eq!(reopen(root)?.cycle_review(id)?.0, State::Applied);
        Ok(())
    }
}
