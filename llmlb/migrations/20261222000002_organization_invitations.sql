CREATE TABLE organization_invitations (
    id TEXT PRIMARY KEY NOT NULL,
    organization_id TEXT NOT NULL REFERENCES organizations(id),
    email TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    expires_at INTEGER NOT NULL,
    token_hash BLOB NOT NULL UNIQUE,
    UNIQUE (organization_id, email)
);
CREATE INDEX invitations_by_email ON organization_invitations(email);
