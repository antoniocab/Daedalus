//! Durable cycle boundaries. Only the owner of the profile runs recovery.
use super::{Edge, Goal, State, Store, transitions};
use crate::patch;
use anyhow::{Context, Result, ensure};
use rusqlite::{TransactionBehavior, params};
use std::path::PathBuf;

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
            Self::Uncertain => "Aplicación incierta. Revisa los archivos antes de continuar",
            Self::NotActive => "El ciclo no está activo",
        })
    }
}
impl std::error::Error for CycleError {}

impl Store {
    pub fn cycle_root(&self) -> Result<PathBuf> {
        let path: String = self.db.query_row(
            "SELECT root FROM projects WHERE id=?",
            [&self.project],
            |r| r.get(0),
        )?;
        let root = PathBuf::from(path);
        ensure!(
            root.is_dir() && root.canonicalize()? == root,
            CycleError::Conflict
        );
        Ok(root)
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
        self.create(
            &format!("host-v1:{label}"),
            Some(key),
            "cycle",
            State::Running,
        )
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

    fn prepare_apply(&mut self, id: i64, code: &str) -> Result<(PathBuf, patch::Receipt)> {
        let root = self.cycle_root()?;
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
            tx.prepare("SELECT 1 FROM cycle_intents WHERE goal=? AND token=?")?
                .exists(params![id, code])?,
            CycleError::ApprovalRequired
        );
        ensure!(!tx.prepare("SELECT 1 FROM cycle_intents WHERE expected IS NOT NULL AND goal IN (SELECT id FROM goals WHERE project=?)")?.exists([&self.project])?,CycleError::Uncertain);
        let receipt: patch::Receipt = serde_json::from_str(&detail)?;
        let expected = patch::expected(&root, &receipt).context(CycleError::Conflict)?;
        ensure!(
            tx.execute(
                "UPDATE cycle_intents SET expected=? WHERE goal=? AND token=? AND expected IS NULL",
                params![expected, id, code]
            )? == 1,
            CycleError::Uncertain
        );
        transitions::record(&tx, &self.project, id, State::Review, "Aplicación iniciada")?;
        tx.commit()?;
        Ok((root, receipt))
    }

    pub fn apply_receipt(&mut self, id: i64, code: &str) -> Result<()> {
        let (root, receipt) = self.prepare_apply(id, code)?;
        patch::apply(&root, &receipt.result.diff, &receipt.base).context(CycleError::Uncertain)?;
        self.reconcile(id).context(CycleError::Uncertain)?;
        Ok(())
    }

    fn reconcile(&mut self, id: i64) -> Result<()> {
        let root = self.cycle_root()?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let expected: String = tx.query_row(
            "SELECT expected FROM cycle_intents WHERE goal=?",
            [id],
            |r| r.get(0),
        )?;
        ensure!(
            patch::base_digest(&root, &patch::snapshot(&root)?)? == expected,
            CycleError::Uncertain
        );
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
        let rows=self.db.prepare("SELECT project,id,state FROM goals WHERE kind='cycle' AND
            ((state='running' AND objective LIKE 'host-v1:%') OR
            (state='review' AND id IN (SELECT goal FROM cycle_intents WHERE expected IS NOT NULL)))")?
            .query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (project, id, state) in rows {
            self.project = project;
            if state == "running" {
                self.finish_host_cycle(
                    id,
                    Err(anyhow::anyhow!(
                        "Host interrumpido. No se repite la ejecución"
                    )),
                )?;
            } else if self.reconcile(id).is_err() {
                // Keep the intent. No other patch may overwrite uncertain effects.
                let tx = self.db.transaction()?;
                if !tx
                    .prepare("SELECT 1 FROM events WHERE goal=? AND detail='operation_uncertain'")?
                    .exists([id])?
                {
                    transitions::record(
                        &tx,
                        &self.project,
                        id,
                        State::Review,
                        "operation_uncertain",
                    )?;
                }
                tx.commit()?;
            }
        }
        self.project.clear();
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

    fn intent(root: &Path) -> Result<(i64, String, Receipt)> {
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
        store.prepare_apply(g.id, &token)?;
        Ok((g.id, token, receipt))
    }
    fn reopen(root: &Path) -> Result<Store> {
        let mut store = Store::open(&root.join("db"), root)?;
        let project = store.project_id().parse()?;
        store.recover_host_cycles()?;
        assert!(store.select_project(project)?);
        Ok(store)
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
