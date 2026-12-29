use super::Store;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

impl Store {
    // Only aggregate recognized labels, never expose arbitrary provider strings
    // from imported conversations or attribute a past turn to a current alias.
    pub fn project_turns(&self) -> Result<std::collections::BTreeMap<String, u64>> {
        self.cycle_root()?;
        let mut stmt = self.db.prepare(
            "WITH turns AS (
            SELECT json_extract(body,'$.provider') AS provider FROM chat_events
            WHERE project=? AND json_extract(body,'$.kind')='user')
            SELECT CASE
                WHEN provider='cabra' THEN 'cabra'
                WHEN provider GLOB 'codex/*' THEN 'codex'
                WHEN provider GLOB 'claude/*' THEN 'claude'
                WHEN provider GLOB 'api/*' THEN 'api'
                WHEN provider GLOB 'opencode-go/*' THEN 'opencode-go'
                WHEN provider GLOB 'opencode/*' THEN 'opencode'
                ELSE 'unknown' END, count(*) FROM turns GROUP BY 1",
        )?;
        Ok(stmt
            .query_map([&self.project], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn usage_cache(&self, profile: Uuid) -> Result<Option<(String, bool)>> {
        Ok(self
            .db
            .query_row(
                "SELECT snapshot,failed FROM usage_cache WHERE profile=?",
                [profile.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
    /// Only a recognized active account may refresh a Codex profile. Preserve
    /// historical readings of other accounts, but mark them stale.
    pub fn record_codex_usage(
        &mut self,
        key: Option<&str>,
        snapshot: Option<&str>,
    ) -> Result<Option<Uuid>> {
        let tx = self.db.transaction()?;
        tx.execute("UPDATE usage_cache SET failed=1 WHERE profile IN (SELECT id FROM runtime_profiles WHERE adapter='codex')",[])?;
        let mut updated = None;
        if let (Some(key), Some(data)) = (key, snapshot) {
            anyhow::ensure!(
                key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid fingerprint"
            );
            let profile:Option<String>=tx.query_row("SELECT p.id FROM runtime_profiles p JOIN runtime_instances i ON p.id=i.profile WHERE i.project=? AND p.adapter='codex' AND (p.account_key=? OR p.account_key IS NULL) LIMIT 1",params![self.project,key],|r|r.get(0)).optional()?;
            if let Some(id) = profile {
                tx.execute(
                    "UPDATE runtime_profiles SET account_key=? WHERE id=? AND account_key IS NULL",
                    params![key, id],
                )?;
                tx.execute("INSERT INTO usage_cache VALUES(?,?,0) ON CONFLICT(profile) DO UPDATE SET snapshot=excluded.snapshot,failed=0",params![id,data])?;
                updated = Some(id.parse()?);
            }
        }
        tx.commit()?;
        Ok(updated)
    }

    // Only the owner writes normalized data. A failed refresh invalidates the
    // old reading without moving its timestamp or replacing it with zero.
    pub fn record_usage(&mut self, profile: Uuid, snapshot: Option<&str>) -> Result<()> {
        if let Some(data) = snapshot {
            self.db.execute("INSERT INTO usage_cache VALUES(?,?,0) ON CONFLICT(profile) DO UPDATE SET snapshot=excluded.snapshot,failed=0",params![profile.to_string(),data])?;
        } else {
            self.db.execute(
                "UPDATE usage_cache SET failed=1 WHERE profile=?",
                [profile.to_string()],
            )?;
        }
        Ok(())
    }
}
