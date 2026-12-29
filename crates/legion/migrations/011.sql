-- Numeric IDs are local cursors. The UUID survives a portable restore.
CREATE TABLE IF NOT EXISTS goal_links (
    goal INTEGER PRIMARY KEY,
    project TEXT NOT NULL,
    uuid TEXT NOT NULL,
    thread TEXT,
    UNIQUE(project, uuid),
    FOREIGN KEY(project, goal) REFERENCES goals(project, id) ON DELETE CASCADE,
    FOREIGN KEY(project, thread) REFERENCES chat_sessions(project, id)
);
CREATE INDEX IF NOT EXISTS goal_thread ON goal_links(project, thread);
CREATE TRIGGER IF NOT EXISTS detach_goals BEFORE DELETE ON chat_sessions
BEGIN
    UPDATE goal_links SET thread=NULL WHERE project=OLD.project AND thread=OLD.id;
END;
PRAGMA user_version=11;
