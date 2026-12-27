-- Local execution state, excluded from portable exports.
CREATE TABLE IF NOT EXISTS cycle_intents(
    goal INTEGER PRIMARY KEY REFERENCES goals(id) ON DELETE CASCADE,
    token TEXT NOT NULL, expected TEXT
);
CREATE TABLE IF NOT EXISTS delegation_policy(
    project TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    mode TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS cycle_time(
    goal INTEGER PRIMARY KEY REFERENCES goals(id) ON DELETE CASCADE,
    charged_ms INTEGER NOT NULL CHECK(charged_ms BETWEEN 0 AND 3600000)
);
CREATE TABLE IF NOT EXISTS cycle_checkpoints(
    goal INTEGER PRIMARY KEY REFERENCES goals(id) ON DELETE CASCADE,
    phase TEXT NOT NULL, payload TEXT
);
CREATE TABLE IF NOT EXISTS quota_schedule(
    goal INTEGER PRIMARY KEY REFERENCES goals(id) ON DELETE CASCADE,
    calls INTEGER NOT NULL DEFAULT 0, retry INTEGER NOT NULL DEFAULT 0,
    wake INTEGER, binding TEXT, payload TEXT);
CREATE TABLE IF NOT EXISTS quota_cooldown(profile TEXT PRIMARY KEY, until_utc INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS runtime_profiles(
    id TEXT PRIMARY KEY NOT NULL, adapter TEXT NOT NULL, account_key TEXT,
    is_default INTEGER NOT NULL CHECK(is_default IN (0,1)),
    CHECK(is_default=1 OR account_key IS NOT NULL),
    UNIQUE(adapter,account_key)
);
CREATE TABLE IF NOT EXISTS runtime_instances(
    id TEXT PRIMARY KEY NOT NULL, project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    alias TEXT NOT NULL COLLATE NOCASE, profile TEXT NOT NULL REFERENCES runtime_profiles(id),
    spec TEXT NOT NULL, thread TEXT, UNIQUE(project,alias)
);
CREATE UNIQUE INDEX IF NOT EXISTS default_profile ON runtime_profiles(adapter) WHERE is_default=1;
CREATE INDEX IF NOT EXISTS quota_wakeup ON quota_schedule(wake,goal) WHERE wake IS NOT NULL;
CREATE TABLE IF NOT EXISTS usage_cache(
    profile TEXT PRIMARY KEY REFERENCES runtime_profiles(id), snapshot TEXT NOT NULL, failed INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS runtime_identity(
    id INTEGER PRIMARY KEY CHECK(id=1), salt BLOB NOT NULL
);
INSERT OR IGNORE INTO runtime_identity VALUES (1,randomblob(32));
