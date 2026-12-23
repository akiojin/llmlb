-- Record changes to instance settings in the same append-only audit table (Issue #1047).
-- SQLite cannot alter a CHECK constraint, so the table is rebuilt with every row kept.
DROP TRIGGER management_events_no_update;
DROP TRIGGER management_events_no_delete;

CREATE TABLE management_events_new (
    id INTEGER PRIMARY KEY,
    occurred_at TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    target_type TEXT NOT NULL CHECK (target_type IN ('api_key', 'user', 'setting')),
    target_id TEXT NOT NULL,
    organization_id TEXT,
    action TEXT NOT NULL,
    before_json TEXT,
    after_json TEXT NOT NULL
);
INSERT INTO management_events_new
    (id, occurred_at, actor_id, target_type, target_id, organization_id, action, before_json, after_json)
SELECT id, occurred_at, actor_id, target_type, target_id, organization_id, action, before_json, after_json
FROM management_events;
DROP TABLE management_events;
ALTER TABLE management_events_new RENAME TO management_events;

CREATE TRIGGER management_events_no_update BEFORE UPDATE ON management_events
BEGIN
    SELECT RAISE(ABORT, 'audit_record_is_kept');
END;
CREATE TRIGGER management_events_no_delete BEFORE DELETE ON management_events
BEGIN
    SELECT RAISE(ABORT, 'audit_record_is_kept');
END;
