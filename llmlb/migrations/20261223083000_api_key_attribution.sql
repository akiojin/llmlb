-- Issue #1031: an API key belongs to one user and one organization, chosen by the
-- global administrator who issued it. Keys that existed before stay unattributed
-- (kind, user_id and organization_id all NULL) until #1033 decides about them.

-- Service accounts hold keys but have no password. Accounts are disabled in place.
ALTER TABLE users ADD COLUMN service INTEGER NOT NULL DEFAULT 0
    CHECK (service = 0 OR (service = 1 AND role = 'viewer'));
ALTER TABLE users ADD COLUMN disabled_at TEXT;

-- Only accounts that can sign in count as administrators.
DROP TRIGGER users_last_admin_delete_guard;
DROP TRIGGER users_last_admin_update_guard;
CREATE TRIGGER users_last_admin_delete_guard
BEFORE DELETE ON users
WHEN OLD.role = 'admin' AND OLD.disabled_at IS NULL
     AND (SELECT COUNT(*) FROM users WHERE role = 'admin' AND disabled_at IS NULL) <= 1
BEGIN
    SELECT RAISE(ABORT, 'last_administrator');
END;
CREATE TRIGGER users_last_admin_update_guard
BEFORE UPDATE OF role, disabled_at ON users
WHEN OLD.role = 'admin' AND OLD.disabled_at IS NULL
     AND (NEW.role != 'admin' OR NEW.disabled_at IS NOT NULL)
     AND (SELECT COUNT(*) FROM users WHERE role = 'admin' AND disabled_at IS NULL) <= 1
BEGIN
    SELECT RAISE(ABORT, 'last_administrator');
END;

-- Rebuilt to remove the cascade from users: the issuer's ID and the key's record
-- outlive both accounts. No table references api_keys.
CREATE TABLE api_keys_attributed (
    id TEXT PRIMARY KEY NOT NULL,
    key_hash TEXT UNIQUE NOT NULL,
    key_prefix TEXT,
    name TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at TEXT NOT NULL,
    expires_at TEXT,
    permissions TEXT,
    kind TEXT CHECK (kind IN ('personal', 'shared')),
    user_id TEXT,
    organization_id TEXT REFERENCES organizations(id),
    revoked_at TEXT,
    last_used_at TEXT,
    CHECK (
        (kind IS NULL AND user_id IS NULL AND organization_id IS NULL)
        OR (kind IS NOT NULL AND user_id IS NOT NULL
            AND organization_id IS NOT NULL AND expires_at IS NOT NULL)
    )
);
INSERT INTO api_keys_attributed
    (id, key_hash, key_prefix, name, created_by, created_at, expires_at, permissions)
SELECT id, key_hash, key_prefix, name, created_by, created_at, expires_at, permissions
FROM api_keys;
DROP TABLE api_keys;
ALTER TABLE api_keys_attributed RENAME TO api_keys;

CREATE INDEX idx_api_keys_created_by_name ON api_keys(created_by, name);
CREATE INDEX idx_api_keys_user ON api_keys(user_id);
CREATE INDEX idx_api_keys_organization ON api_keys(organization_id, user_id);

CREATE TRIGGER trg_api_keys_reject_duplicate_name_insert
BEFORE INSERT ON api_keys
WHEN EXISTS (
    SELECT 1 FROM api_keys
    WHERE created_by = NEW.created_by AND name = NEW.name AND revoked_at IS NULL
)
BEGIN
    SELECT RAISE(ABORT, 'API key name already exists for this user');
END;
CREATE TRIGGER trg_api_keys_reject_duplicate_name_update
BEFORE UPDATE OF name ON api_keys
WHEN NEW.name IS NOT OLD.name AND EXISTS (
    SELECT 1 FROM api_keys
    WHERE created_by = NEW.created_by AND name = NEW.name AND revoked_at IS NULL
      AND id <> OLD.id
)
BEGIN
    SELECT RAISE(ABORT, 'API key name already exists for this user');
END;

-- The issuer never changes. An attribution, once recorded, never changes.
CREATE TRIGGER trg_api_keys_fixed_attribution
BEFORE UPDATE OF id, created_by, kind, user_id, organization_id ON api_keys
WHEN NEW.id IS NOT OLD.id OR NEW.created_by IS NOT OLD.created_by
     OR (OLD.kind IS NOT NULL AND (
            NEW.kind IS NOT OLD.kind
            OR NEW.user_id IS NOT OLD.user_id
            OR NEW.organization_id IS NOT OLD.organization_id))
BEGIN
    SELECT RAISE(ABORT, 'api_key_attribution_is_fixed');
END;
CREATE TRIGGER trg_api_keys_final_revocation
BEFORE UPDATE OF revoked_at ON api_keys
WHEN OLD.revoked_at IS NOT NULL AND NEW.revoked_at IS NOT OLD.revoked_at
BEGIN
    SELECT RAISE(ABORT, 'api_key_revocation_is_final');
END;
CREATE TRIGGER trg_api_keys_keep_record
BEFORE DELETE ON api_keys
BEGIN
    SELECT RAISE(ABORT, 'api_key_record_is_kept');
END;

-- Attribution of a request, fixed when its record is written from the accepted key.
ALTER TABLE request_history ADD COLUMN user_id TEXT;
ALTER TABLE request_history ADD COLUMN organization_id TEXT;

-- Audit only (AUD-001 FR-012): changes to keys and accounts, kept without limit.
-- Never store credentials here. scripts/checks/audit-separation.json lists readers.
CREATE TABLE management_events (
    id INTEGER PRIMARY KEY,
    occurred_at TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    target_type TEXT NOT NULL CHECK (target_type IN ('api_key', 'user')),
    target_id TEXT NOT NULL,
    organization_id TEXT,
    action TEXT NOT NULL,
    before_json TEXT,
    after_json TEXT NOT NULL
);
CREATE TRIGGER management_events_no_update BEFORE UPDATE ON management_events
BEGIN
    SELECT RAISE(ABORT, 'audit_record_is_kept');
END;
CREATE TRIGGER management_events_no_delete BEFORE DELETE ON management_events
BEGIN
    SELECT RAISE(ABORT, 'audit_record_is_kept');
END;
CREATE TRIGGER organization_events_no_update BEFORE UPDATE ON organization_events
BEGIN
    SELECT RAISE(ABORT, 'audit_record_is_kept');
END;
CREATE TRIGGER organization_events_no_delete BEFORE DELETE ON organization_events
BEGIN
    SELECT RAISE(ABORT, 'audit_record_is_kept');
END;
