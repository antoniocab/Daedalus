-- Only v8 catalogs with the adapter-keyed registry. Save rows inside
-- the migration transaction, then use the same schema as a fresh install.
CREATE TABLE IF NOT EXISTS runtime_instances(
    id TEXT PRIMARY KEY, project TEXT, alias TEXT, adapter TEXT, spec TEXT, thread TEXT
);
CREATE TEMP TABLE profiles_v8 AS SELECT id,adapter FROM runtime_profiles;
CREATE TEMP TABLE instances_v8 AS
SELECT id,project,alias,(SELECT id FROM runtime_profiles WHERE adapter=i.adapter) AS profile,spec,thread
FROM runtime_instances i;
DROP TABLE runtime_instances;
DROP TABLE runtime_profiles;
