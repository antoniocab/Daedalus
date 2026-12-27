use super::Store;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

impl Store {
    // Only aggregate recognized labels, never expose arbitrary provider strings
    // from imported conversations or attribute a past turn to a current alias.
    pub fn project_turns(&self) -> Result<std::collections::BTreeMap<String, u64>> {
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
        if !self
            .db
            .prepare("SELECT 1 FROM sqlite_schema WHERE name='usage_cache' AND type='table'")?
            .exists([])?
        {
            return Ok(None);
        }
        Ok(self
            .db
            .query_row(
                "SELECT snapshot,failed FROM usage_cache WHERE profile=?",
                [profile.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
    pub(super) fn ensure_usage_cache(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS usage_cache(profile TEXT PRIMARY KEY REFERENCES runtime_profiles(id),snapshot TEXT NOT NULL,failed INTEGER NOT NULL)")?;
        Ok(())
    }
    // Only the owner writes normalized data. A failed refresh invalidates the
    // old reading without moving its timestamp or replacing it with zero.
    pub fn record_usage(&mut self, profile: Uuid, snapshot: Option<&str>) -> Result<()> {
        self.ensure_usage_cache()?;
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
