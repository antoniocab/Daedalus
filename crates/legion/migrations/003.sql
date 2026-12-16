CREATE TABLE effort_settings (
    project TEXT PRIMARY KEY,
    policy_json TEXT NOT NULL
);
PRAGMA user_version=3;
