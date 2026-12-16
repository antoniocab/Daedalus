CREATE TABLE goals (
    id INTEGER PRIMARY KEY,
    project TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('manual', 'pilot')),
    request_key TEXT,
    objective TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('queued','paused','cancelled','running','review','failed')),
    UNIQUE(project, kind, request_key)
);
CREATE INDEX goals_project ON goals(project, id);

CREATE TABLE events (
    seq INTEGER PRIMARY KEY,
    goal INTEGER NOT NULL REFERENCES goals(id),
    state TEXT NOT NULL,
    detail TEXT NOT NULL,
    created TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX events_goal ON events(goal, seq);

-- The initial evidence subgraph is private to one run. A node is (goal, label).
CREATE TABLE evidence (
    goal INTEGER NOT NULL REFERENCES goals(id),
    source TEXT NOT NULL,
    relation TEXT NOT NULL,
    target TEXT NOT NULL,
    PRIMARY KEY(goal, source, relation, target)
) WITHOUT ROWID;
PRAGMA user_version=1;

CREATE TABLE project_settings (
    project TEXT PRIMARY KEY,
    mode_json TEXT NOT NULL
);
