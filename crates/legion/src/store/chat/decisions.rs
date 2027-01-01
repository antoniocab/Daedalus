use super::*;
use crate::{GoalError, MemoryInput};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Decision {
    pub id: i64,
    pub source: String,
    pub relation: String,
    pub target: String,
    pub pending: bool,
    pub pinned: bool,
    pub excluded: bool,
    pub shared: bool,
    pub goal: Option<i64>,
    pub state: String,
}
#[derive(Serialize)]
pub struct Notebook {
    pub decisions: Vec<Decision>,
    pub confirmation: String,
    pub active: bool,
    pub title: String,
}
fn validate(source: &str, relation: &str, target: &str) -> Result<()> {
    for (field, max) in [(source, 256), (relation, 80), (target, 2048)] {
        ensure!(
            !field.trim().is_empty() && field.len() <= max && !field.chars().any(char::is_control),
            MemoryInput("Decisión no válida")
        );
    }
    Ok(())
}
impl Store {
    pub fn thread_has_live_goal(&self, t: Uuid) -> Result<bool> {
        Ok(self.db.prepare(
            "SELECT 1 FROM goal_links l JOIN goals g ON g.id=l.goal AND g.project=l.project
             WHERE l.project=? AND l.thread=? AND g.state IN ('queued','running','paused','review')"
        )?.exists(params![self.project,t.to_string()])?)
    }
    pub fn decide(
        &mut self,
        thread: Uuid,
        source: &str,
        relation: &str,
        target: &str,
        pending: bool,
    ) -> Result<i64> {
        self.cycle_root()?;
        validate(source, relation, target)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let thread = thread.to_string();
        ensure!(
            tx.prepare("SELECT 1 FROM chat_sessions WHERE project=? AND id=?")?
                .exists(params![self.project, thread])?,
            GoalError::UnknownThread
        );
        tx.execute("INSERT OR IGNORE INTO facts(project,source,relation,target,independent,pending) VALUES(?,?,?,?,0,?)",params![self.project,source,relation,target,pending])?;
        let id=tx.query_row("SELECT id FROM facts WHERE project=? AND goal IS NULL AND source=? AND relation=? AND target=?",params![self.project,source,relation,target],|r|r.get(0))?;
        tx.execute(
            "INSERT OR IGNORE INTO fact_threads VALUES(?,?,?)",
            params![self.project, id, thread],
        )?;
        if !pending {
            tx.execute(
                "UPDATE facts SET pending=0 WHERE project=? AND id=?",
                params![self.project, id],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn revise_decision(&self, d: &Decision) -> Result<()> {
        self.cycle_root()?;
        validate(&d.source, &d.relation, &d.target)?;
        ensure!(self.db.execute("UPDATE facts SET source=?,relation=?,target=?,pending=?,pinned=?,excluded=? WHERE project=? AND id=?",
            params![d.source,d.relation,d.target,d.pending,d.pinned,d.excluded,self.project,d.id]).map_err(|e| {
                if e.sqlite_error().is_some_and(|err| err.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE) {
                    anyhow::Error::from(GoalError::Conflict)
                } else { e.into() }
            })?==1,MemoryInput("Recuerdo ausente"));
        Ok(())
    }

    pub fn notebook(&self, thread: Option<Uuid>) -> Result<Notebook> {
        self.cycle_root()?;
        let tx = self.db.unchecked_transaction()?;
        let view = self.review_decisions(thread)?;
        tx.commit()?;
        Ok(view)
    }
    fn review_decisions(&self, thread: Option<Uuid>) -> Result<Notebook> {
        let mut title = String::new();
        let mut hash = Sha256::new();
        let mut active = false;
        if let Some(t) = thread {
            let info = self.thread_info(t)?.ok_or(GoalError::UnknownThread)?;
            hash.update(serde_json::to_vec(&(&self.project, t, &info))?);
            title = info.0;
            active = self.responding(t)? || self.thread_has_live_goal(t)?;
        }
        let mut stmt=self.db.prepare("SELECT f.id,f.source,f.relation,f.target,f.pending,f.pinned,f.excluded,
            f.independent OR EXISTS(SELECT 1 FROM fact_threads x WHERE x.project=f.project AND x.fact=f.id AND x.thread<>?2),
            f.goal,coalesce(g.state,'usuario') FROM facts f
            LEFT JOIN goals g ON g.project=f.project AND g.id=f.goal
            LEFT JOIN goal_links l ON l.project=f.project AND l.goal=f.goal
            WHERE f.project=?1 AND (?2 IS NULL OR l.thread=?2 OR EXISTS
                (SELECT 1 FROM fact_threads x WHERE x.project=f.project AND x.fact=f.id AND x.thread=?2))
            ORDER BY f.pinned DESC,f.id DESC")?;
        let decisions = stmt
            .query_map(params![self.project, thread.map(|t| t.to_string())], |r| {
                Ok(Decision {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    relation: r.get(2)?,
                    target: r.get(3)?,
                    pending: r.get(4)?,
                    pinned: r.get(5)?,
                    excluded: r.get(6)?,
                    shared: r.get(7)?,
                    goal: r.get(8)?,
                    state: r.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        hash.update(serde_json::to_vec(&decisions)?);
        Ok(Notebook {
            decisions,
            confirmation: format!("{:x}", hash.finalize()),
            active,
            title,
        })
    }

    pub fn delete_reviewed(&self, thread: Uuid, confirmation: &str, keep: &[i64]) -> Result<()> {
        self.cycle_root()?;
        let tx = rusqlite::Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let review = self.review_decisions(Some(thread))?;
        ensure!(!review.active, GoalError::InvalidTransition);
        ensure!(review.confirmation == confirmation, GoalError::Conflict);
        let mut retained = keep
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>();
        ensure!(retained.len() == keep.len(), GoalError::Conflict);
        for d in review.decisions {
            if d.shared {
                continue;
            }
            if retained.remove(&d.id) {
                tx.execute(
                    "UPDATE facts SET independent=1,pending=0 WHERE project=? AND id=?",
                    params![self.project, d.id],
                )?;
            } else {
                tx.execute(
                    "DELETE FROM facts WHERE project=? AND id=?",
                    params![self.project, d.id],
                )?;
            }
        }
        ensure!(retained.is_empty(), GoalError::Conflict);
        // Attachments are paths in the draft and events, never owned project files.
        // Foreign keys cascade events and links. detach_goals preserves independent evidence.
        ensure!(
            tx.execute(
                "DELETE FROM chat_sessions WHERE project=? AND id=?",
                params![self.project, thread.to_string()]
            )? == 1,
            GoalError::UnknownThread
        );
        tx.commit()?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reviewed_delete_preserves_only_authorized_facts_and_other_sources() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(&dir.path().join("db"), dir.path())?;
        let a = store.new_thread("uno".into(), None)?;
        let b = store.new_thread("dos".into(), None)?;
        let keep = store.decide(a, "motor", "usa", "Legion", false)?;
        let drop_id = store.decide(a, "obsoleto", "usa", "abandonado", false)?;
        let shared = store.decide(a, "datos", "usa", "SQLite", false)?;
        assert_eq!(shared, store.decide(b, "datos", "usa", "SQLite", false)?);
        let pending = store.decide(a, "pendiente", "usa", "experimental", true)?;
        assert!(store.recall("experimental", 0, 5, 4096)?.is_empty());
        let old = store.notebook(Some(a))?;
        store.chat_append(a, &super::super::tests::user(Uuid::new_v4()))?;
        let busy = store.notebook(Some(a))?;
        assert!(busy.active && store.delete_reviewed(a, &busy.confirmation, &[]).is_err());
        store.chat_append(a, &Body::Cancelled)?;
        store.draft(
            a,
            &Draft {
                text: "private".into(),
                attachments: vec!["doc.md".into()],
            },
            Uuid::nil(),
        )?;
        store.chat_append(a, &Body::Archive)?;
        assert!(store.delete_reviewed(a, &old.confirmation, &[]).is_err());
        let data = store.export(false)?.remove(0).1;
        let mut restored = Store::open(&dir.path().join("restored"), dir.path())?;
        restored.import(&data, "snapshot", false, || Ok(()))?;
        restored.select_project(data.id)?;
        let view = restored.notebook(Some(a))?;
        assert_eq!(view.decisions.len(), 4);
        assert_eq!(view.decisions.iter().filter(|d| d.shared).count(), 1);
        let view = store.notebook(Some(a))?;
        assert!(
            store
                .delete_reviewed(a, &view.confirmation, &[99999])
                .is_err()
        );
        assert_eq!(store.notebook(Some(a))?.decisions.len(), 4);
        store.delete_reviewed(a, &view.confirmation, &[keep])?;
        assert!(store.thread_info(a)?.is_none() && store.chat_next(a, 0)?.is_none());
        assert_eq!(store.notebook(Some(b))?.decisions[0].id, shared);
        assert!(!store.notebook(Some(b))?.decisions[0].shared);
        assert_eq!(store.recall("Legion", 0, 5, 4096)?.len(), 1);
        assert!(store.recall("abandonado", 0, 5, 4096)?.is_empty());
        assert!(
            store
                .notebook(None)?
                .decisions
                .iter()
                .all(|d| d.id != pending && d.id != drop_id)
        );
        let mut d = store
            .notebook(None)?
            .decisions
            .into_iter()
            .find(|d| d.id == keep)
            .unwrap();
        let mut duplicate = d.clone();
        duplicate.source = "datos".into();
        duplicate.relation = "usa".into();
        duplicate.target = "SQLite".into();
        assert!(matches!(
            store
                .revise_decision(&duplicate)
                .unwrap_err()
                .downcast_ref::<GoalError>(),
            Some(GoalError::Conflict)
        ));
        d.target = "Rust".into();
        d.pinned = true;
        store.revise_decision(&d)?;
        assert!(store.recall("Legion", 0, 5, 4096)?.is_empty());
        assert_eq!(store.recall("Rust", 0, 5, 4096)?.len(), 1);
        d.excluded = true;
        store.revise_decision(&d)?;
        assert!(store.recall("Rust", 0, 5, 4096)?.is_empty());
        let mut turn = super::super::tests::user(Uuid::new_v4());
        if let Body::User { provider, .. } = &mut turn {
            *provider = "codex/test".into();
        }
        store.chat_append(b, &turn)?;
        assert_eq!(store.recall("Rust", 0, 5, 4096)?.len(), 1);
        assert!(!store.db.prepare("PRAGMA foreign_key_check")?.exists([])?);
        Ok(())
    }
}
