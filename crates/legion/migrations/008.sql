CREATE TABLE chat_sessions(
    project TEXT NOT NULL REFERENCES projects(id),
    id TEXT NOT NULL,
    title TEXT NOT NULL,
    draft TEXT NOT NULL,
    PRIMARY KEY(project,id)
) WITHOUT ROWID;

-- A cursor belongs to a thread. Portable snapshots keep the original sequence.
CREATE TABLE chat_events(
    project TEXT NOT NULL,
    session TEXT NOT NULL,
    seq INTEGER NOT NULL CHECK(seq>0),
    created TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    body TEXT NOT NULL CHECK(json_valid(body)),
    PRIMARY KEY(project,session,seq),
    FOREIGN KEY(project,session) REFERENCES chat_sessions(project,id) ON DELETE CASCADE
) WITHOUT ROWID;
CREATE UNIQUE INDEX chat_request ON chat_events(project,session,json_extract(body,'$.request'))
    WHERE json_extract(body,'$.kind')='user';
PRAGMA user_version=8;
