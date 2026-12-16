-- The active graph is a projection. Original goal evidence stays immutable.
CREATE UNIQUE INDEX goals_project_id ON goals(project,id);
CREATE TABLE facts(
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project TEXT NOT NULL,
    goal INTEGER,
    source TEXT NOT NULL,
    relation TEXT NOT NULL,
    target TEXT NOT NULL,
    created TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    FOREIGN KEY(project,goal) REFERENCES goals(project,id)
);
CREATE UNIQUE INDEX facts_once ON facts(project,ifnull(goal,0),source,relation,target);
CREATE INDEX facts_from ON facts(project,source COLLATE NOCASE,id DESC);
CREATE INDEX facts_to ON facts(project,target COLLATE NOCASE,id DESC);
CREATE VIRTUAL TABLE facts_search USING fts5(
    source, relation, target, content='facts', content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER fact_added AFTER INSERT ON facts BEGIN
    INSERT INTO facts_search(rowid,source,relation,target)
        VALUES(new.id,new.source,new.relation,new.target);
END;
CREATE TRIGGER fact_removed AFTER DELETE ON facts BEGIN
    INSERT INTO facts_search(facts_search,rowid,source,relation,target)
        VALUES('delete',old.id,old.source,old.relation,old.target);
END;
INSERT INTO facts(project,goal,source,relation,target,created)
    SELECT g.project,g.id,e.source,e.relation,e.target,
        coalesce((SELECT created FROM events WHERE goal=g.id AND state='review' ORDER BY seq LIMIT 1),
                 (SELECT created FROM events WHERE goal=g.id ORDER BY seq LIMIT 1),'desconocida')
    FROM evidence e JOIN goals g ON g.id=e.goal;
CREATE TRIGGER record_evidence AFTER INSERT ON evidence BEGIN
    INSERT INTO facts(project,goal,source,relation,target)
        SELECT project,id,new.source,new.relation,new.target FROM goals WHERE id=new.goal;
END;
PRAGMA user_version=5;
