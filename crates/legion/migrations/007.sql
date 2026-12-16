-- Only this table knows the local checkout. The other project columns hold UUIDs.
CREATE TABLE projects(
    id TEXT PRIMARY KEY NOT NULL,
    root TEXT NOT NULL UNIQUE,
    imported TEXT,
    approval_salt TEXT NOT NULL DEFAULT ''
);
PRAGMA user_version=7;
