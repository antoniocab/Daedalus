//! Reconciliation never applies a diff. The caller owns the project's write
//! permit (or the offline profile lease) throughout inspection and resolution.
use super::*;
use rusqlite::OptionalExtension;

#[derive(PartialEq, Eq)]
pub struct Intent {
    project: String,
    root: PathBuf,
    binding: String,
    id: i64,
    seq: i64,
    approval: String,
    base: String,
    expected: String,
}

pub struct Inspection {
    intent: Intent,
    observed: String,
}

impl Intent {
    pub fn inspect(self) -> Result<Inspection> {
        ensure!(
            super::super::identity::evidence(&self.root)? == self.binding,
            CycleError::Conflict
        );
        let files = patch::snapshot(&self.root)?;
        let observed = patch::base_digest(&self.root, &files)?;
        Ok(Inspection {
            intent: self,
            observed,
        })
    }
}

impl Inspection {
    pub fn outcome(&self) -> State {
        if self.observed == self.intent.expected {
            State::Applied
        } else if self.observed == self.intent.base {
            State::Review
        } else {
            State::Rejected
        }
    }

    pub fn confirmation(&self) -> Result<String> {
        let i = &self.intent;
        patch::digest(&serde_json::to_vec(&(
            "legion/reconcile/v1",
            &i.project,
            &i.root,
            i.id,
            i.seq,
            &i.approval,
            &i.base,
            &i.expected,
            &self.observed,
        ))?)
    }
}

fn intent(db: &rusqlite::Connection, project: &str, id: i64) -> Result<Intent> {
    let (root, binding) = super::super::identity::verified_checkout(db, project)?;
    let (approval,expected,seq):(String,String,i64)=db.query_row(
        "SELECT i.token,i.expected,(SELECT MAX(seq) FROM events WHERE goal=g.id)
         FROM cycle_intents i JOIN goals g ON g.id=i.goal
         WHERE g.project=? AND g.id=? AND g.kind='cycle' AND g.state='review' AND i.expected IS NOT NULL",
        params![project,id],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))
    ).optional()?.ok_or(CycleError::NotActive)?;
    let (_, detail) = Store::review_row(db, project, id)?;
    let receipt: patch::Receipt = serde_json::from_str(&detail)?;
    Ok(Intent {
        project: project.into(),
        root,
        binding,
        id,
        seq,
        approval,
        base: receipt.base,
        expected,
    })
}

impl Store {
    pub fn patch_intent(&self, id: i64) -> Result<Intent> {
        intent(&self.db, &self.project, id)
    }

    pub fn confirm_recovery(&mut self, check: Inspection, code: &str) -> Result<State> {
        ensure!(code == check.confirmation()?, CycleError::Conflict);
        self.resolve_inspection(check)
    }

    fn resolve_inspection(&mut self, check: Inspection) -> Result<State> {
        let next = check.outcome();
        let id = check.intent.id;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            intent(&tx, &self.project, id)? == check.intent,
            CycleError::Conflict
        );
        let detail = match next {
            State::Applied => "Aplicación verificada",
            State::Review => "Base intacta. Intento cancelado, se requiere una nueva aprobación",
            State::Rejected => {
                "Intento incierto descartado por el usuario. Archivos conservados sin verificar la aplicación"
            }
            _ => unreachable!(),
        };
        if next == State::Review {
            transitions::record(&tx, &self.project, id, next, detail)?;
        } else {
            transitions::transition(&tx, &self.project, id, State::Review, next, detail)?;
        }
        ensure!(
            tx.execute("DELETE FROM cycle_intents WHERE goal=?", [id])? == 1,
            CycleError::Conflict
        );
        tx.commit()?;
        Ok(next)
    }

    // Only exact observations may be resolved without human confirmation.
    pub fn recover_attempt(&mut self, id: i64, observed: Option<Inspection>) -> Result<()> {
        if let Some(check) = observed {
            ensure!(check.intent.id == id, CycleError::Conflict);
            if check.outcome() != State::Rejected {
                return self.resolve_inspection(check).map(|_| ());
            }
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = intent(&tx, &self.project, id)?;
        if !tx
            .prepare(
                "SELECT 1 FROM events WHERE goal=? AND seq=? AND detail='operation_uncertain'",
            )?
            .exists(params![id, current.seq])?
        {
            transitions::record(&tx, &self.project, id, State::Review, "operation_uncertain")?;
        }
        tx.commit()?;
        Ok(())
    }
}
