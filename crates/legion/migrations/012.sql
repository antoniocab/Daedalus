-- Existing graph entries have independent provenance.
CREATE UNIQUE INDEX IF NOT EXISTS fact_project ON facts(project,id);
CREATE TABLE IF NOT EXISTS fact_threads(
    project TEXT NOT NULL, fact INTEGER NOT NULL, thread TEXT NOT NULL,
    PRIMARY KEY(project,fact,thread),
    FOREIGN KEY(project,fact) REFERENCES facts(project,id) ON DELETE CASCADE,
    FOREIGN KEY(project,thread) REFERENCES chat_sessions(project,id) ON DELETE CASCADE
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS thread_facts ON fact_threads(project,thread);
CREATE TRIGGER IF NOT EXISTS fact_edited AFTER UPDATE OF source,relation,target ON facts BEGIN
    INSERT INTO facts_search(facts_search,rowid,source,relation,target)
        VALUES('delete',old.id,old.source,old.relation,old.target);
    INSERT INTO facts_search(rowid,source,relation,target)
        VALUES(new.id,new.source,new.relation,new.target);
END;
PRAGMA user_version=12;
