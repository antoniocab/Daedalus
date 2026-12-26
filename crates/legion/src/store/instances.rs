//! One local profile reference per adapter in the host catalog. No tokens or paths.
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
    fn registry(&self) -> Result<()> {
        ensure!(!self.project.is_empty(), "no selected project");
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS runtime_profiles(
            adapter TEXT PRIMARY KEY,id TEXT UNIQUE NOT NULL);
            CREATE TABLE IF NOT EXISTS runtime_instances(
            id TEXT PRIMARY KEY,project TEXT NOT NULL,alias TEXT NOT NULL COLLATE NOCASE,
            adapter TEXT NOT NULL REFERENCES runtime_profiles(adapter),spec TEXT NOT NULL,
            thread TEXT, UNIQUE(project,alias));",
        )?;
        Ok(())
    }
    pub fn register_instance(
        &mut self,
        alias: &str,
        adapter: &str,
        spec: &str,
        thread: Option<Uuid>,
    ) -> Result<()> {
        self.registry()?;
        let tx = self.db.transaction()?;
        let existing: Option<(String, String, Option<String>)> = tx
            .query_row(
                "SELECT adapter,spec,thread FROM runtime_instances WHERE project=? AND alias=?",
                params![self.project, alias],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let thread = thread.map(|id| id.to_string());
        if let Some(old) = existing {
            ensure!(
                old == (adapter.to_owned(), spec.to_owned(), thread),
                GoalError::Conflict
            );
            return Ok(());
        }
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM runtime_instances WHERE project=?",
            [&self.project],
            |r| r.get(0),
        )?;
        ensure!(count < 12, GoalError::Conflict);
        tx.execute(
            "INSERT INTO runtime_profiles(adapter,id) VALUES (?,?) ON CONFLICT(adapter) DO NOTHING",
            params![adapter, Uuid::new_v4().to_string()],
        )?;
        tx.execute("INSERT INTO runtime_instances(id,project,alias,adapter,spec,thread) VALUES(?,?,?,?,?,?)",
            params![Uuid::new_v4().to_string(),self.project,alias,adapter,spec,thread])?;
        tx.commit()?;
        Ok(())
    }
    pub fn bindings(&self) -> Result<Vec<Binding>> {
        self.registry()?;
        let mut stmt=self.db.prepare("SELECT i.id,i.alias,p.id,i.adapter,i.spec,i.thread FROM runtime_instances i JOIN runtime_profiles p USING(adapter) WHERE i.project=? ORDER BY i.alias")?;
        let mut rows = stmt.query([&self.project])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(Binding {
                id: row.get::<_, String>(0)?.parse()?,
                alias: row.get(1)?,
                profile: row.get::<_, String>(2)?.parse()?,
                adapter: row.get(3)?,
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
        quota::pending(&self.db, &binding.pool(), binding.id)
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
        quota::apply(
            &mut store.db,
            &pool,
            1,
            Action::Refresh {
                name: "5h".into(),
                window: Window {
                    observed_at: 1,
                    ttl: 100,
                    used: 5000,
                    reset_at: 18001,
                    duration: 18000,
                    source: Source::Observed,
                },
            },
        )?;
        let request = || Action::Reserve {
            request: Request {
                key: "one".into(),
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
            quota::apply(&mut store.db, &pool, 1, op)?.decision,
            Decision::Granted
        );
        assert_eq!(store.instance_charge(&b)?, Some(false));
        drop(store);
        let mut store = Store::open(&path, dir.path())?;
        store.recover_reservations()?;
        assert_eq!(store.instance_charge(&b)?, Some(true));
        assert!(store.remove_instance(b.id).is_err());
        assert_eq!(
            quota::apply(&mut store.db, &pool, 2, Action::Status)?.available,
            Some(4500)
        );
        quota::apply(
            &mut store.db,
            &pool,
            2,
            Action::Finish {
                key: "one".into(),
                actual: 400,
            },
        )?;
        store.remove_instance(b.id)?;
        assert!(store.bindings()?.is_empty());
        Ok(())
    }
}
