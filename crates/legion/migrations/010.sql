-- A portable UUID survives moves and restores. Local evidence never travels.
-- Legacy paths are deliberately unverified until the owner confirms them.
CREATE TABLE projects_v10(
    id TEXT PRIMARY KEY NOT NULL,
    root TEXT UNIQUE,
    detached_root TEXT,
    binding TEXT UNIQUE,
    imported TEXT,
    approval_salt TEXT NOT NULL DEFAULT '',
    CHECK ((root IS NULL) <> (detached_root IS NULL))
);
INSERT INTO projects_v10(id,root,imported,approval_salt)
    SELECT id,root,imported,approval_salt FROM projects;
DROP TABLE projects;
ALTER TABLE projects_v10 RENAME TO projects;
PRAGMA user_version=10;
