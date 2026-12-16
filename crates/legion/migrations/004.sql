-- Expand the kind constraint without changing any goal IDs or child rows.
CREATE TABLE goals_v4 (
    id INTEGER PRIMARY KEY,
    project TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('manual', 'pilot', 'delegation', 'cycle')),
    request_key TEXT,
    objective TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('queued','paused','cancelled','running','review','failed','applied','rejected')),
    UNIQUE(project, kind, request_key)
);
INSERT INTO goals_v4 SELECT id, project, kind, request_key, objective, state FROM goals;
DROP TABLE goals;
ALTER TABLE goals_v4 RENAME TO goals;
CREATE INDEX goals_project ON goals(project, id);
PRAGMA user_version=4;
