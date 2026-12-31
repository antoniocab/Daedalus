//! Local account fingerprints belong to the catalog. No tokens or paths.
use super::{GoalError, Store};
use crate::quota::{self, Pool};
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

pub struct Binding {
    pub id: Uuid,
    pub alias: String,
    pub profile: Uuid,
    pub adapter: String,
    pub default_profile: bool,
    pub account_bound: bool,
    pub spec: String,
    pub thread: Option<Uuid>,
}
impl Binding {
    pub fn pool(&self) -> Pool {
        Pool {
            provider: self.adapter.clone(),
            account: self.profile.to_string(),
            group: "all".into(),
        }
    }
}
impl Store {
    pub fn identity_salt(&self) -> Result<Vec<u8>> {
        Ok(self
            .db
            .query_row("SELECT salt FROM runtime_identity WHERE id=1", [], |row| {
                row.get(0)
            })?)
    }
    pub fn register_instance(
        &mut self,
        alias: &str,
        adapter: &str,
        spec: &str,
        thread: Option<Uuid>,
    ) -> Result<()> {
        self.register_account_instance(alias, adapter, spec, thread, None)
    }

    pub fn register_account_instance(
        &mut self,
        alias: &str,
        adapter: &str,
        spec: &str,
        thread: Option<Uuid>,
        key: Option<&str>,
    ) -> Result<()> {
        self.cycle_root()?;
        let tx = self.db.transaction()?;
        // Never split an existing pool when attaching its first verified identity.
        tx.execute(
            "INSERT OR IGNORE INTO runtime_profiles(id,adapter,is_default) VALUES(?,?,1)",
            params![Uuid::new_v4().to_string(), adapter],
        )?;
        if let Some(key) = key {
            ensure!(
                key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()),
                GoalError::Conflict
            );
            tx.execute("UPDATE runtime_profiles SET account_key=? WHERE adapter=? AND is_default=1 AND account_key IS NULL",params![key,adapter])?;
            tx.execute("INSERT OR IGNORE INTO runtime_profiles(id,adapter,account_key,is_default) VALUES(?,?,?,0)",params![Uuid::new_v4().to_string(),adapter,key])?;
        }
        let profile:String=tx.query_row("SELECT id FROM runtime_profiles WHERE adapter=?1 AND ((?2 IS NULL AND is_default=1) OR account_key=?2)",params![adapter,key],|r|r.get(0))?;
        let thread = thread.map(|t| t.to_string());
        let existing:Option<bool>=tx.query_row("SELECT profile=? AND spec=? AND thread IS ? FROM runtime_instances WHERE project=? AND alias=?",params![profile,spec,thread,self.project,alias],|r|r.get(0)).optional()?;
        if let Some(same) = existing {
            ensure!(same, GoalError::Conflict);
            tx.commit()?;
            return Ok(());
        }
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM runtime_instances WHERE project=?",
            [&self.project],
            |r| r.get(0),
        )?;
        ensure!(count < 12, GoalError::Conflict);
        tx.execute("INSERT INTO runtime_instances(id,project,alias,profile,spec,thread) VALUES(?,?,?,?,?,?)",
            params![Uuid::new_v4().to_string(),self.project,alias,profile,spec,thread])?;
        tx.commit()?;
        Ok(())
    }
    pub fn bindings(&self) -> Result<Vec<Binding>> {
        self.cycle_root()?;
        let mut stmt=self.db.prepare("SELECT i.id,i.alias,p.id,p.adapter,i.spec,i.thread,p.is_default,p.account_key IS NOT NULL FROM runtime_instances i JOIN runtime_profiles p ON p.id=i.profile WHERE i.project=? ORDER BY i.alias")?;
        let mut rows = stmt.query([&self.project])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(Binding {
                id: row.get::<_, String>(0)?.parse()?,
                alias: row.get(1)?,
                profile: row.get::<_, String>(2)?.parse()?,
                adapter: row.get(3)?,
                default_profile: row.get(6)?,
                account_bound: row.get(7)?,
                spec: row.get(4)?,
                thread: row
                    .get::<_, Option<String>>(5)?
                    .map(|s| s.parse())
                    .transpose()?,
            });
        }
        Ok(result)
    }
    pub fn remove_instance(&mut self, id: Uuid) -> Result<()> {
        let binding = self
            .bindings()?
            .into_iter()
            .find(|b| b.id == id)
            .ok_or(GoalError::Missing)?;
        ensure!(
            self.instance_charge(&binding)?.is_none(),
            GoalError::Conflict
        );
        self.db.execute(
            "DELETE FROM runtime_instances WHERE project=? AND id=?",
            params![self.project, id.to_string()],
        )?;
        Ok(())
    }
    pub fn instance_charge(&self, binding: &Binding) -> Result<Option<bool>> {
        Ok(self.reservation(binding)?.map(|(uncertain, _)| uncertain))
    }
    pub fn reservation(&self, binding: &Binding) -> Result<Option<(bool, String)>> {
        Ok(quota::pending(&self.db, &binding.pool(), binding.id)?.map(|c| (c.uncertain, c.key)))
    }
    // Never replay an interrupted call or refund an unknown charge. The instance
    // and reservation must still match the operator's observation after restart.
    pub fn reconcile_reservation(&mut self, id: Uuid, reservation: Uuid) -> Result<()> {
        let binding = self
            .bindings()?
            .into_iter()
            .find(|b| b.id == id)
            .ok_or(GoalError::Missing)?;
        let pool = binding.pool();
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let call = quota::pending(&tx, &pool, id)?.ok_or(GoalError::Conflict)?;
        ensure!(
            call.uncertain && call.project == self.project && call.key == reservation.to_string(),
            GoalError::Conflict
        );
        quota::apply_in(
            &tx,
            &pool,
            super::schedule::unix_time()?,
            quota::Action::Finish {
                key: call.key,
                actual: call.cost,
            },
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn recover_reservations(&mut self) -> Result<()> {
        quota::recover(&mut self.db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::{Action, Decision, Instance, Priority, Request, Source, Window};
    #[test]
    fn restart_retains_debit_and_protects_binding() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("catalog");
        let mut store = Store::open(&path, dir.path())?;
        store.register_instance("worker", "mock", "{}", None)?;
        let b = store.bindings()?.pop().unwrap();
        let pool = b.pool();
        let key = Uuid::new_v4();
        let now = crate::store::schedule::unix_time()?;
        quota::apply(
            &mut store.db,
            &pool,
            now,
            Action::Refresh {
                name: "5h".into(),
                window: Window {
                    observed_at: now,
                    ttl: 100,
                    used: 5000,
                    reset_at: now + 18000,
                    duration: 18000,
                    source: Source::Observed,
                },
            },
        )?;
        let request = || Action::Reserve {
            request: Request {
                key: key.to_string(),
                cost: 500,
                priority: Priority::Important,
                instance: Instance {
                    id: b.id.to_string(),
                    project: store.project_id().into(),
                    role: "executor".into(),
                    model: "mock".into(),
                },
            },
        };
        let op = request();
        assert_eq!(
            quota::apply(&mut store.db, &pool, now, op)?.decision,
            Decision::Granted
        );
        assert_eq!(store.instance_charge(&b)?, Some(false));
        assert!(store.reconcile_reservation(b.id, key).is_err());
        drop(store);
        let mut store = Store::open(&path, dir.path())?;
        store.recover_reservations()?;
        assert_eq!(store.instance_charge(&b)?, Some(true));
        assert!(store.remove_instance(b.id).is_err());
        assert_eq!(
            quota::apply(&mut store.db, &pool, now, Action::Status)?.available,
            Some(4500)
        );
        assert!(store.reconcile_reservation(b.id, Uuid::new_v4()).is_err());
        assert!(store.reconcile_reservation(Uuid::new_v4(), key).is_err());
        store.reconcile_reservation(b.id, key)?;
        assert!(store.reconcile_reservation(b.id, key).is_err());
        let report = quota::apply(
            &mut store.db,
            &pool,
            crate::store::schedule::unix_time()?,
            Action::Status,
        )?;
        assert_eq!(report.active, 0);
        assert_eq!(report.available, Some(4500));
        store.remove_instance(b.id)?;
        assert!(store.bindings()?.is_empty());
        Ok(())
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    use rusqlite::Connection;
    #[test]
    fn identities_isolate_balances_across_restart_and_projects() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("db");
        let mut s = Store::open(&path, d.path())?;
        let salt = s.identity_salt()?;
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        s.register_instance("a", "codex", "{}", None)?;
        let first = s.bindings()?[0].profile;
        assert_eq!(s.record_codex_usage(Some(&a), Some("first"))?, Some(first));
        s.register_account_instance("b", "codex", "{}", None, Some(&b))?;
        let second = s.bindings()?[1].profile;
        assert_ne!(first, second);
        assert!(
            s.register_account_instance("a", "codex", "{}", None, Some(&b))
                .is_err()
        );
        assert_eq!(
            s.record_codex_usage(Some(&b), Some("second"))?,
            Some(second)
        );
        assert_eq!(s.usage_cache(first)?, Some(("first".into(), true)));
        s.throttle_profile(first, 100)?;
        drop(s);
        let mut s = Store::open(&path, d.path())?;
        assert_eq!(s.identity_salt()?, salt);
        assert_eq!(s.cooldown(second)?, None);
        assert_eq!(s.usage_cache(second)?, Some(("second".into(), false)));
        let other = d.path().join("project");
        std::fs::create_dir(&other)?;
        let p = s.register_project(&other)?;
        s.select_project(p)?;
        s.register_account_instance("c", "codex", "{}", None, Some(&a))?;
        assert_eq!(s.bindings()?[0].profile, first);
        assert_eq!(s.cooldown(first)?, Some(100));
        assert_eq!(s.record_codex_usage(Some(&b), Some("other"))?, None);
        assert_eq!(s.usage_cache(second)?, Some(("second".into(), true)));
        Ok(())
    }

    fn legacy(path: &std::path::Path, full: bool, broken: bool) -> Result<(String, String)> {
        let mut s = Store::open(path, path.parent().unwrap())?;
        s.add("legacy", None)?;
        let project = s.project_id().to_string();
        let profile = Uuid::new_v4().to_string();
        s.db.execute_batch(
            "PRAGMA foreign_keys=OFF;
            DROP TABLE runtime_instances; DROP TABLE usage_cache; DROP TABLE runtime_profiles;
            DROP TABLE runtime_identity; DROP TABLE quota_schedule; DROP TABLE quota_cooldown;
            DROP TABLE quota_seen; DROP TABLE quota_pools; PRAGMA user_version=8;",
        )?;
        if full {
            s.db.execute_batch("CREATE TABLE runtime_profiles(adapter TEXT PRIMARY KEY,id TEXT UNIQUE NOT NULL);
                CREATE TABLE runtime_instances(id TEXT PRIMARY KEY,project TEXT NOT NULL,alias TEXT NOT NULL,adapter TEXT NOT NULL REFERENCES runtime_profiles(adapter),spec TEXT NOT NULL,thread TEXT);
                CREATE TABLE usage_cache(profile TEXT PRIMARY KEY REFERENCES runtime_profiles(id),snapshot TEXT NOT NULL,failed INTEGER NOT NULL);")?;
            s.db.execute("INSERT INTO runtime_profiles VALUES('codex',?)", [&profile])?;
            s.db.execute(
                "INSERT INTO runtime_instances VALUES(?,?,'test',?,'{}',NULL)",
                params![
                    Uuid::new_v4().to_string(),
                    project,
                    if broken { "unknown" } else { "codex" }
                ],
            )?;
            s.db.execute("INSERT INTO usage_cache VALUES(?,'cached',0)", [&profile])?;
        }
        Ok((project, profile))
    }
    #[test]
    fn migrate_partial_and_complete_v8_and_reopen_backup() -> Result<()> {
        for full in [false, true] {
            let d = tempfile::tempdir()?;
            let path = d.path().join("db");
            let (project, profile) = legacy(&path, full, false)?;
            let mut s = Store::open_catalog(&path)?;
            s.resolve_project(project.parse()?, d.path(), crate::ProjectDecision::Bind)?;
            assert_eq!(s.project_id(), project);
            assert_eq!(s.list()?[0].objective, "legacy");
            assert_eq!(
                s.db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))?,
                12
            );
            assert!(!s.db.prepare("PRAGMA foreign_key_check")?.exists([])?);
            if full {
                assert_eq!(s.bindings()?[0].profile.to_string(), profile);
                assert_eq!(
                    s.usage_cache(profile.parse()?)?,
                    Some(("cached".into(), true))
                );
            }
            drop(s);
            let backup = std::fs::read_dir(d.path())?
                .flatten()
                .find(|f| f.file_name().to_string_lossy().contains("pre-v8"))
                .unwrap();
            std::fs::copy(backup.path(), d.path().join("restore"))?;
            let mut restored = Store::open_catalog(&d.path().join("restore"))?;
            restored.resolve_project(project.parse()?, d.path(), crate::ProjectDecision::Bind)?;
            assert_eq!(restored.project_id(), project);
            assert_eq!(restored.bindings()?.len(), usize::from(full));
        }
        Ok(())
    }
    #[test]
    fn invalid_v8_reference_rolls_back_without_dropping_data() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("db");
        legacy(&path, true, true)?;
        assert!(Store::open_catalog(&path).is_err());
        let db = Connection::open(path)?;
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))?,
            8
        );
        assert_eq!(
            db.query_row("SELECT adapter FROM runtime_instances", [], |r| r
                .get::<_, String>(0))?,
            "unknown"
        );
        Ok(())
    }
}
