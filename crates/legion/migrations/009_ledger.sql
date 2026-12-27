CREATE TABLE IF NOT EXISTS quota_pools (id TEXT PRIMARY KEY, ledger TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS quota_seen (
    pool TEXT, request_key TEXT, PRIMARY KEY(pool,request_key)
) WITHOUT ROWID;
