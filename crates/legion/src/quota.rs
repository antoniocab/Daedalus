//! Account-scoped admission control. The caller supplies UTC seconds and
//! snapshots, never credentials. Amounts are basis points of each window.
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    pub provider: String,
    pub account: String,
    pub group: String,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub id: String,
    pub project: String,
    pub model: String,
    pub role: String,
}
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Observed,
    Estimated,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub duration: u64,
    pub reset_at: u64,
    pub observed_at: u64,
    pub ttl: u64,
    pub used: u16,
    pub source: Source,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub reserve: u16,
    pub priority: u16,
    pub reduce: u16,
    pub parallel: u16,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            reserve: 1000,
            priority: 2500,
            reduce: 5000,
            parallel: 4,
        }
    }
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Normal,
    Important,
    Manual,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub key: String,
    pub instance: Instance,
    pub priority: Priority,
    /// Conservative upper estimate across all applicable windows.
    pub cost: u16,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Expect { name: String },
    Configure { policy: Policy },
    Refresh { name: String, window: Window },
    Reserve { request: Request },
    Finish { key: String, actual: u16 },
    Status,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Updated,
    Granted,
    Duplicate,
    Unknown,
    Stale,
    Insufficient,
    Protected,
    PriorityOnly,
    Busy,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub pool: Pool,
    pub now: u64,
    pub decision: Decision,
    pub available: Option<u16>,
    pub active: usize,
    pub missing: std::collections::BTreeSet<String>,
    pub windows: BTreeMap<String, Window>,
}
#[derive(Serialize, Deserialize)]
struct Charge {
    #[serde(default)]
    uncertain: bool,
    request: Request,
    finished: Option<(u64, u16)>,
}
#[derive(Default, Serialize, Deserialize)]
struct Ledger {
    missing: std::collections::BTreeSet<String>,
    clock: u64,
    policy: Policy,
    windows: BTreeMap<String, Window>,
    calls: BTreeMap<String, Charge>,
}
impl Ledger {
    // A snapshot can cover completed calls only when strictly newer. Never
    // release in-flight work on restart or infer a refill from elapsed time.
    fn remaining(&self) -> Option<u16> {
        if !self.missing.is_empty() {
            return None;
        }
        self.windows
            .values()
            .map(|w| {
                if self.clock >= w.reset_at || self.clock - w.observed_at >= w.ttl {
                    return None;
                }
                let mut left = 10000 - w.used;
                for c in self.calls.values() {
                    let cost = match c.finished {
                        None => c.request.cost,
                        Some((at, _)) if at < w.observed_at => continue,
                        Some((_, cost)) => cost,
                    };
                    left = left.saturating_sub(cost);
                }
                Some(left)
            })
            .reduce(|a, b| Some(a?.min(b?)))
            .flatten()
    }
    fn active(&self) -> usize {
        self.calls.values().filter(|c| c.finished.is_none()).count()
    }
    fn decide(&self, r: &Request) -> Result<Decision> {
        use Decision::*;
        ensure!((1..=10000).contains(&r.cost), "invalid cost");
        for s in [
            &r.key,
            &r.instance.id,
            &r.instance.project,
            &r.instance.model,
            &r.instance.role,
        ] {
            valid(s)?;
        }
        if let Some(old) = self.calls.get(&r.key) {
            ensure!(old.request == *r, "key reused for another request");
            return Ok(Duplicate);
        }
        let Some(left) = self.remaining() else {
            return Ok(if self.windows.is_empty() || !self.missing.is_empty() {
                Unknown
            } else {
                Stale
            });
        };
        if left < r.cost {
            return Ok(Insufficient);
        }
        let p = &self.policy;
        let manual = r.priority == Priority::Manual;
        if !manual && left - r.cost < p.reserve {
            return Ok(Protected);
        }
        if left <= p.priority && r.priority == Priority::Normal {
            return Ok(PriorityOnly);
        }
        let limit = if !manual && left <= p.reduce {
            (p.parallel / 2).max(1)
        } else {
            p.parallel
        };
        if self.calls.len() >= 128
            || self.active() >= usize::from(limit)
            || self
                .calls
                .values()
                .any(|c| c.finished.is_none() && c.request.instance.id == r.instance.id)
        {
            return Ok(Busy);
        }
        Ok(Granted)
    }
    fn update(&mut self, now: u64, action: Action) -> Result<Decision> {
        ensure!(now >= self.clock, "clock moved backwards");
        self.clock = now;
        match action {
            Action::Expect { name } => {
                valid(&name)?;
                if !self.windows.contains_key(&name) {
                    self.missing.insert(name);
                }
            }
            Action::Configure { policy: p } => {
                ensure!(
                    p.reserve <= p.priority
                        && p.priority <= p.reduce
                        && p.reduce <= 10000
                        && p.parallel > 0,
                    "invalid policy"
                );
                self.policy = p;
            }
            Action::Refresh { name, window: w } => {
                valid(&name)?;
                ensure!(
                    w.used <= 10000
                        && w.ttl > 0
                        && w.observed_at <= now
                        && w.reset_at > w.observed_at
                        && w.reset_at - w.observed_at <= w.duration,
                    "invalid snapshot"
                );
                if let Some(prev) = self.windows.get(&name) {
                    ensure!(w.observed_at > prev.observed_at, "outdated snapshot");
                    ensure!(w.duration == prev.duration, "window duration changed");
                }
                self.missing.remove(&name);
                self.windows.insert(name, w);
            }
            Action::Reserve { request } => {
                let d = self.decide(&request)?;
                if d == Decision::Granted {
                    self.calls.insert(
                        request.key.clone(),
                        Charge {
                            request,
                            finished: None,
                            uncertain: false,
                        },
                    );
                }
                return Ok(d);
            }
            Action::Finish { key, actual } => {
                ensure!(actual <= 10000, "invalid charge");
                let call = self
                    .calls
                    .get_mut(&key)
                    .ok_or_else(|| anyhow::anyhow!("unknown request"))?;
                if let Some((_, old)) = call.finished {
                    ensure!(old == actual, "conflicting charge");
                    return Ok(Decision::Duplicate);
                }
                call.finished = Some((now, actual));
            }
            Action::Status => {}
        }
        Ok(Decision::Updated)
    }
}
fn valid(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty() && s.len() <= 256 && s.trim() == s && !s.chars().any(char::is_control),
        "invalid identifier"
    );
    Ok(())
}

/// Use a dedicated local ledger connection. Only Granted authorizes a launch.
/// Keep the entire check and reservation inside one SQLite writer transaction.
pub fn apply(db: &mut Connection, pool: &Pool, now: u64, action: Action) -> Result<Report> {
    for s in [&pool.provider, &pool.account, &pool.group] {
        valid(s)?;
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let report = apply_in(&tx, pool, now, action)?;
    tx.commit()?;
    Ok(report)
}
pub(crate) fn apply_in(
    tx: &rusqlite::Transaction<'_>,
    pool: &Pool,
    now: u64,
    action: Action,
) -> Result<Report> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS quota_pools (id TEXT PRIMARY KEY, ledger TEXT NOT NULL)",
    )?;
    let id = serde_json::to_string(pool)?;
    let raw: Option<String> = tx
        .query_row("SELECT ledger FROM quota_pools WHERE id=?1", [&id], |row| {
            row.get(0)
        })
        .optional()?;
    let mut ledger: Ledger = raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    tx.execute_batch("CREATE TABLE IF NOT EXISTS quota_seen(pool TEXT, request_key TEXT, PRIMARY KEY(pool,request_key)) WITHOUT ROWID")?;
    let archived = if let Action::Reserve { request } = &action {
        tx.prepare("SELECT 1 FROM quota_seen WHERE pool=? AND request_key=?")?
            .exists(params![id, request.key])?
    } else {
        false
    };
    let decision = if archived {
        Decision::Duplicate
    } else {
        ledger.update(now, action)?
    };
    // Keep only a replay marker once all balances cover the final charge.
    let mut archive = tx.prepare("INSERT OR IGNORE INTO quota_seen VALUES(?,?)")?;
    let mut covered = Vec::new();
    for (key, charge) in &ledger.calls {
        if let Some((at, _)) = charge.finished
            && ledger.windows.values().all(|w| w.observed_at > at)
        {
            archive.execute(params![id, key])?;
            covered.push(key.clone());
        }
    }
    drop(archive);
    for key in covered {
        ledger.calls.remove(&key);
    }
    tx.execute("INSERT INTO quota_pools VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET ledger=excluded.ledger",params![id,serde_json::to_string(&ledger)?])?;
    Ok(Report {
        pool: pool.clone(),
        now,
        decision,
        available: ledger.remaining(),
        active: ledger.active(),
        missing: ledger.missing,
        windows: ledger.windows,
    })
}

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub pool: Pool,
    pub now: u64,
    pub action: Action,
}

/// Replay a bounded scenario without opening the user profile or starting agents.
pub fn simulate(steps: Vec<Step>) -> Result<Vec<Report>> {
    ensure!(steps.len() <= 1024, "too many steps");
    let mut db = Connection::open_in_memory()?;
    steps
        .into_iter()
        .map(|s| apply(&mut db, &s.pool, s.now, s.action))
        .collect()
}

fn has_ledger(db: &Connection) -> Result<bool> {
    Ok(db
        .prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='quota_pools'")?
        .exists([])?)
}

pub(crate) struct Pending {
    pub uncertain: bool,
    pub key: String,
    pub cost: u16,
    pub project: String,
}
pub(crate) fn pending(db: &Connection, pool: &Pool, id: uuid::Uuid) -> Result<Option<Pending>> {
    if !has_ledger(db)? {
        return Ok(None);
    }
    let raw: Option<String> = db
        .query_row(
            "SELECT ledger FROM quota_pools WHERE id=?",
            [serde_json::to_string(pool)?],
            |row| row.get(0),
        )
        .optional()?;
    let Some(raw) = raw else { return Ok(None) };
    let ledger: Ledger = serde_json::from_str(&raw)?;
    let id = id.to_string();
    Ok(ledger
        .calls
        .values()
        .find(|c| c.finished.is_none() && c.request.instance.id == id)
        .map(|c| Pending {
            uncertain: c.uncertain,
            key: c.request.key.clone(),
            cost: c.request.cost,
            project: c.request.instance.project.clone(),
        }))
}

// Called once when the host acquires its catalog. Retain the full debit until
// the owner has evidence of completion. Never infer cancellation from a crash.
pub(crate) fn recover(db: &mut Connection) -> Result<()> {
    if !has_ledger(db)? {
        return Ok(());
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let rows = tx
        .prepare("SELECT id,ledger FROM quota_pools")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, raw) in rows {
        let mut ledger: Ledger = serde_json::from_str(&raw)?;
        let mut changed = false;
        for c in ledger
            .calls
            .values_mut()
            .filter(|c| c.finished.is_none() && !c.uncertain)
        {
            c.uncertain = true;
            changed = true;
        }
        if changed {
            tx.execute(
                "UPDATE quota_pools SET ledger=? WHERE id=?",
                params![serde_json::to_string(&ledger)?, id],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}
