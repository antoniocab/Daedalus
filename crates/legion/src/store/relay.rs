//! Append-only pilot handoffs. The original review and its evidence remain immutable.
use super::{State, Store, transitions};
use anyhow::{Result, ensure};
use rusqlite::{TransactionBehavior, params};

impl Store {
    pub fn pilot_review(&self, id: i64) -> Result<String> {
        Ok(self.db.query_row("SELECT e.detail FROM goals g JOIN events e ON e.goal=g.id
            WHERE g.project=? AND g.id=? AND g.kind='pilot' AND g.state='review' AND e.state='review'
            ORDER BY e.seq LIMIT 1",params![self.project,id],|row|row.get(0))?)
    }

    pub fn pilot_origin(&self, id: i64) -> Result<String> {
        Ok(self.db.query_row("SELECT e.target FROM evidence e JOIN goals g ON e.goal=g.id
        WHERE g.project=? AND g.id=? AND g.kind='pilot' AND g.state='review' AND e.relation='delegada_a'
        GROUP BY g.id HAVING count(*)=1",params![self.project,id],|row|row.get(0))?)
    }

    /// Optimistic cursor keeps two approvals of the same preview from both taking effect.
    pub fn record_pilot_relay(
        &mut self,
        id: i64,
        after: i64,
        expected: &crate::Mode,
        detail: &str,
    ) -> Result<i64> {
        ensure!(
            detail.len() <= 4096 && detail.starts_with("relay-v1 "),
            "Evento de relevo inválido"
        );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mode: String = tx.query_row(
            "SELECT mode_json FROM project_settings WHERE project=?",
            [&self.project],
            |r| r.get(0),
        )?;
        ensure!(
            &serde_json::from_str::<crate::Mode>(&mode)? == expected,
            "El equipo ha cambiado"
        );
        let current: i64 = tx.query_row(
            "SELECT MAX(e.seq) FROM events e JOIN goals g ON g.id=e.goal
        WHERE g.project=? AND g.id=? AND g.kind='pilot' AND g.state='review'",
            params![self.project, id],
            |r| r.get(0),
        )?;
        ensure!(current == after, "Vista previa caducada");
        transitions::record(&tx, &self.project, id, State::Review, detail)?;
        let seq = tx.last_insert_rowid();
        tx.commit()?;
        Ok(seq)
    }
}
