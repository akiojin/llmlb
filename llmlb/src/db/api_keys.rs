//! API keys: issue, attribution, state and revocation.
//!
//! Authentication and every list read the same joined snapshot, so a key shown
//! as active is one that the next request accepts.

use super::management_events::{record, Target};
use crate::common::auth::ApiKeyPermission;
use crate::common::error::{CommonError, LbError};
use chrono::{DateTime, Duration, Utc};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{SqliteConnection, SqliteExecutor, SqlitePool};
use tracing::warn;
use uuid::Uuid;

/// Longest validity of a key, counted from its issue (TEN-001 FR-019).
pub const MAX_VALID_DAYS: i64 = 365;
/// How often `last_used_at` is written for a key in constant use.
const LAST_USED_PRECISION: Duration = Duration::seconds(60);

/// Whether a key is one person's or shared by an organization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyKind {
    /// Stops when its issuer is disabled or deleted.
    Personal,
    /// Survives its issuer and can be stopped by the organization's administrators.
    Shared,
}

impl KeyKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Shared => "shared",
        }
    }
}

/// Whether the next request with the key is accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyState {
    /// Accepted.
    Active,
    /// Past its expiry.
    Expired,
    /// Stopped for good.
    Revoked,
    /// Refused because its account, organization or membership is not usable.
    Unavailable,
}

/// A key joined with the current state of everything it depends on.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct KeySnapshot {
    pub id: String,
    pub name: String,
    pub key_prefix: Option<String>,
    pub kind: Option<String>,
    pub created_by: String,
    pub user_id: Option<String>,
    pub organization_id: Option<String>,
    pub created_at: String,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
    pub last_used_at: Option<String>,
    permissions: Option<String>,
    pub issuer_name: Option<String>,
    issuer_enabled: bool,
    issuer_is_admin: bool,
    pub user_name: Option<String>,
    pub user_service: bool,
    user_enabled: bool,
    pub organization_name: Option<String>,
    member: bool,
}

// Snapshot queries append only fixed predicates and bind all values.
const SNAPSHOT: &str = "SELECT k.id,k.name,k.key_prefix,k.kind,k.created_by,k.user_id,
 k.organization_id,k.created_at,k.expires_at,k.revoked_at,k.last_used_at,k.permissions,
 i.username AS issuer_name,
 (i.id IS NOT NULL AND i.disabled_at IS NULL) AS issuer_enabled,
 (i.role IS 'admin') AS issuer_is_admin,
 u.username AS user_name, COALESCE(u.service,0) AS user_service,
 (u.id IS NOT NULL AND u.disabled_at IS NULL) AS user_enabled,
 o.name AS organization_name,
 (m.user_id IS NOT NULL AND o.state IS 'active') AS member
 FROM api_keys k
 LEFT JOIN users i ON i.id=k.created_by
 LEFT JOIN users u ON u.id=k.user_id
 LEFT JOIN organizations o ON o.id=k.organization_id
 LEFT JOIN organization_memberships m
   ON m.organization_id=k.organization_id AND m.user_id=k.user_id";

fn parse_time(value: &str) -> Result<DateTime<Utc>, LbError> {
    DateTime::parse_from_rfc3339(value)
        .map(|time| time.with_timezone(&Utc))
        .map_err(|_| LbError::Database("An API key has an unreadable time".into()))
}

impl KeySnapshot {
    pub fn is_shared(&self) -> bool {
        self.kind.as_deref() == Some(KeyKind::Shared.as_str())
    }

    pub fn expires_at(&self) -> Result<Option<DateTime<Utc>>, LbError> {
        self.expires_at.as_deref().map(parse_time).transpose()
    }

    /// The state at `now`. An unreadable record is an error, never "active".
    pub fn state(&self, now: DateTime<Utc>) -> Result<KeyState, LbError> {
        if self.revoked_at.is_some() {
            return Ok(KeyState::Revoked);
        }
        if self.expires_at()?.is_some_and(|expiry| expiry <= now) {
            return Ok(KeyState::Expired);
        }
        let usable = match self.kind {
            // Keys from before attribution act for their creator.
            None => self.issuer_enabled,
            Some(_) => {
                self.user_enabled && self.member && (self.is_shared() || self.issuer_enabled)
            }
        };
        Ok(if usable {
            KeyState::Active
        } else {
            KeyState::Unavailable
        })
    }

    /// Whether the issuer still holds the right that the key delegates.
    pub fn delegated(&self) -> bool {
        self.issuer_enabled && self.issuer_is_admin
    }

    pub fn permissions(&self) -> Vec<ApiKeyPermission> {
        parse_permissions(self.permissions.as_deref())
    }

    /// The recorded values without the secret or its hash.
    fn audit(&self) -> Value {
        json!({
            "name": self.name,
            "kind": self.kind,
            "issuer_id": self.created_by,
            "user_id": self.user_id,
            "organization_id": self.organization_id,
            "permissions": self.permissions(),
            "expires_at": self.expires_at,
            "revoked_at": self.revoked_at,
        })
    }

    async fn record(
        &self,
        db: &mut SqliteConnection,
        actor: &str,
        action: &str,
        before: Option<Value>,
    ) -> Result<(), LbError> {
        let target = Target::ApiKey {
            id: &self.id,
            organization_id: self.organization_id.as_deref(),
        };
        record(db, actor, target, action, before, self.audit()).await
    }
}

fn read_error(error: sqlx::Error) -> LbError {
    LbError::Database(format!("Failed to read API keys: {error}"))
}

/// Find a key by the plaintext presented in a request.
pub(crate) async fn find_by_plaintext(
    pool: &SqlitePool,
    key: &str,
) -> Result<Option<KeySnapshot>, LbError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SNAPSHOT} WHERE k.key_hash=?"
    )))
    .bind(hash(key))
    .fetch_optional(pool)
    .await
    .map_err(read_error)
}

/// Find a key by its ID.
pub(crate) async fn find(
    db: impl SqliteExecutor<'_>,
    id: &str,
) -> Result<Option<KeySnapshot>, LbError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SNAPSHOT} WHERE k.id=?")))
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(read_error)
}

/// All keys, or only those attributed to one organization.
pub(crate) async fn list(
    db: impl SqliteExecutor<'_>,
    organization: Option<&str>,
) -> Result<Vec<KeySnapshot>, LbError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SNAPSHOT} WHERE ?1 IS NULL OR k.organization_id=?1 ORDER BY k.created_at DESC,k.id"
    )))
    .bind(organization)
    .fetch_all(db)
    .await
    .map_err(read_error)
}

/// What a global administrator decides when issuing a key.
pub(crate) struct NewKey<'a> {
    pub name: &'a str,
    pub kind: KeyKind,
    pub user_id: Uuid,
    pub organization_id: Uuid,
    pub permissions: &'a [ApiKeyPermission],
    pub valid_days: i64,
}

fn check_days(days: i64) -> Result<Duration, LbError> {
    if (1..=MAX_VALID_DAYS).contains(&days) {
        Ok(Duration::days(days))
    } else {
        Err(invalid("An expiry of 1 to 365 days is required"))
    }
}

fn invalid(message: &str) -> LbError {
    LbError::Common(CommonError::Validation(message.into()))
}

/// Issue a key in the caller's transaction and return it with its plaintext.
/// The caller must commit before showing the plaintext.
pub(crate) async fn issue(
    db: &mut SqliteConnection,
    issuer: &str,
    new: NewKey<'_>,
) -> Result<(KeySnapshot, String), LbError> {
    let validity = check_days(new.valid_days)?;
    let (id, key, now) = (Uuid::new_v4().to_string(), generate_api_key(), Utc::now());
    let permissions = serde_json::to_string(new.permissions)
        .map_err(|error| LbError::Internal(format!("Failed to store permissions: {error}")))?;
    let inserted = sqlx::query(
        "INSERT INTO api_keys(id,key_hash,key_prefix,name,created_by,created_at,expires_at,
           permissions,kind,user_id,organization_id)
         SELECT ?,?,?,?,?,?,?,?,?,u.id,o.id
         FROM organization_memberships m
         JOIN users u ON u.id=m.user_id AND u.disabled_at IS NULL
         JOIN organizations o ON o.id=m.organization_id AND o.state='active'
         WHERE m.user_id=? AND m.organization_id=?",
    )
    .bind(&id)
    .bind(hash(&key))
    .bind(&key[..10])
    .bind(new.name)
    .bind(issuer)
    .bind(now.to_rfc3339())
    .bind((now + validity).to_rfc3339())
    .bind(permissions)
    .bind(new.kind.as_str())
    .bind(new.user_id.to_string())
    .bind(new.organization_id.to_string())
    .execute(&mut *db)
    .await
    .map_err(|error| write_error(error, new.name))?;
    if inserted.rows_affected() != 1 {
        return Err(invalid(
            "The user must be an active member of the selected organization",
        ));
    }
    let issued = find(&mut *db, &id)
        .await?
        .ok_or_else(|| LbError::Database("The issued API key was not found".into()))?;
    issued.record(db, issuer, "issue", None).await?;
    Ok((issued, key))
}

/// Change the name or the validity of an active key. The validity counts from
/// the issue, so no sequence of updates exceeds the maximum.
pub(crate) async fn update(
    db: &mut SqliteConnection,
    actor: &str,
    current: KeySnapshot,
    name: Option<&str>,
    valid_days: Option<i64>,
) -> Result<KeySnapshot, LbError> {
    let expires_at = match valid_days {
        Some(days) => {
            let expiry = parse_time(&current.created_at)? + check_days(days)?;
            if expiry <= Utc::now() {
                return Err(invalid(
                    "The expiry counts from the issue and must be ahead",
                ));
            }
            Some(expiry.to_rfc3339())
        }
        None => current.expires_at.clone(),
    };
    let name = name.unwrap_or(&current.name);
    sqlx::query("UPDATE api_keys SET name=?,expires_at=? WHERE id=?")
        .bind(name)
        .bind(expires_at)
        .bind(&current.id)
        .execute(&mut *db)
        .await
        .map_err(|error| write_error(error, name))?;
    let updated = find(&mut *db, &current.id)
        .await?
        .ok_or_else(|| LbError::Database("The updated API key was not found".into()))?;
    updated
        .record(db, actor, "update", Some(current.audit()))
        .await?;
    Ok(updated)
}

/// The keys ended by one change.
pub(crate) enum Scope<'a> {
    Key(&'a str),
    Membership {
        organization: &'a str,
        user: &'a str,
    },
    Organization(&'a str),
    /// Keys the account uses, and keys that depend on it as their issuer.
    Account(&'a str),
}

/// Stop keys for good in the caller's transaction, one audit record per key.
pub(crate) async fn revoke(
    db: &mut SqliteConnection,
    actor: &str,
    action: &str,
    scope: Scope<'_>,
) -> Result<usize, LbError> {
    // Scope selects a fixed predicate. IDs are always bound.
    let (condition, first, second) = match scope {
        Scope::Key(id) => ("k.id=?1 AND ?2 IS NULL", id, None),
        Scope::Membership { organization, user } => (
            "k.organization_id=?1 AND k.user_id=?2",
            organization,
            Some(user),
        ),
        Scope::Organization(id) => ("k.organization_id=?1 AND ?2 IS NULL", id, None),
        Scope::Account(id) => (
            "?2 IS NULL AND (k.user_id=?1 OR (k.created_by=?1 AND k.kind IS NOT 'shared'))",
            id,
            None,
        ),
    };
    let keys: Vec<KeySnapshot> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SNAPSHOT} WHERE k.revoked_at IS NULL AND {condition} ORDER BY k.id"
    )))
    .bind(first)
    .bind(second)
    .fetch_all(&mut *db)
    .await
    .map_err(read_error)?;
    let now = Utc::now().to_rfc3339();
    for key in &keys {
        sqlx::query("UPDATE api_keys SET revoked_at=? WHERE id=?")
            .bind(&now)
            .bind(&key.id)
            .execute(&mut *db)
            .await
            .map_err(|error| LbError::Database(format!("Failed to revoke an API key: {error}")))?;
        let revoked = KeySnapshot {
            revoked_at: Some(now.clone()),
            ..key.clone()
        };
        revoked.record(db, actor, action, Some(key.audit())).await?;
    }
    Ok(keys.len())
}

/// Remember an accepted use without delaying the request.
pub(crate) fn touch(pool: &SqlitePool, key: &KeySnapshot, now: DateTime<Utc>) {
    let recent = key
        .last_used_at
        .as_deref()
        .and_then(|at| parse_time(at).ok())
        .is_some_and(|at| now - at < LAST_USED_PRECISION);
    if recent {
        return;
    }
    let (pool, id) = (pool.clone(), key.id.clone());
    tokio::spawn(async move {
        let at = now.to_rfc3339();
        let written = sqlx::query(
            "UPDATE api_keys SET last_used_at=?1
             WHERE id=?2 AND (last_used_at IS NULL OR last_used_at<?1)",
        )
        .bind(at)
        .bind(id)
        .execute(&pool)
        .await;
        if let Err(error) = written {
            warn!("Failed to store the last use of an API key: {error}");
        }
    });
}

/// `sk_` and 32 random letters and digits.
fn generate_api_key() -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::rng();
    let random: String = (0..32)
        .map(|_| CHARSET[rng.random_range(0..CHARSET.len())] as char)
        .collect();
    format!("sk_{random}")
}

fn hash(key: &str) -> String {
    Sha256::digest(key.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn parse_permissions(raw: Option<&str>) -> Vec<ApiKeyPermission> {
    match raw.map(serde_json::from_str) {
        Some(Ok(permissions)) => permissions,
        _ => {
            warn!("API key permissions are missing or unreadable; treating as no permissions");
            Vec::new()
        }
    }
}

fn write_error(error: sqlx::Error, name: &str) -> LbError {
    if error
        .as_database_error()
        .is_some_and(|e| e.message() == "API key name already exists for this user")
    {
        return invalid(&format!("API key with this name already exists: '{name}'"));
    }
    LbError::Database(format!("Failed to store the API key: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> KeySnapshot {
        KeySnapshot {
            id: "key".into(),
            name: "name".into(),
            key_prefix: None,
            kind: Some("personal".into()),
            created_by: "x".into(),
            user_id: Some("y".into()),
            organization_id: Some("a".into()),
            created_at: "2028-02-28T00:00:00+00:00".into(),
            expires_at: Some("2028-03-01T00:00:00+00:00".into()),
            revoked_at: None,
            last_used_at: None,
            permissions: Some("[\"openai.inference\"]".into()),
            issuer_name: None,
            issuer_enabled: true,
            issuer_is_admin: true,
            user_name: None,
            user_service: false,
            user_enabled: true,
            organization_name: None,
            member: true,
        }
    }

    #[test]
    fn api_key_expiry_is_exclusive() {
        let expiry = parse_time("2028-03-01T00:00:00Z").unwrap();
        let key = snapshot();
        let before = expiry - Duration::nanoseconds(1);
        assert_eq!(key.state(before).unwrap(), KeyState::Active);
        assert_eq!(key.state(expiry).unwrap(), KeyState::Expired);
    }

    #[test]
    fn api_key_unreadable_expiry_is_not_unlimited() {
        let mut key = snapshot();
        key.expires_at = Some("soon".into());
        assert!(key.state(Utc::now()).is_err());
    }

    #[test]
    fn api_key_state_needs_every_party() {
        let now = parse_time("2028-02-29T00:00:00Z").unwrap();
        type Break = fn(&mut KeySnapshot);
        // (change, personal, shared, unattributed) still active
        let cases: [(Break, [bool; 3]); 5] = [
            (|_| {}, [true, true, true]),
            (|k| k.issuer_is_admin = false, [true, true, true]),
            (|k| k.issuer_enabled = false, [false, true, false]),
            (|k| k.user_enabled = false, [false, false, true]),
            (|k| k.member = false, [false, false, true]),
        ];
        for (index, (change, expected)) in cases.into_iter().enumerate() {
            for (kind, expected) in [Some("personal"), Some("shared"), None]
                .iter()
                .zip(expected)
            {
                let mut key = snapshot();
                key.kind = kind.map(Into::into);
                change(&mut key);
                assert_eq!(
                    key.state(now).unwrap() == KeyState::Active,
                    expected,
                    "case {index} {kind:?}"
                );
            }
        }
    }

    #[test]
    fn api_key_days_are_bounded() {
        for days in [1, 30, 90, 365] {
            assert_eq!(check_days(days).unwrap(), Duration::days(days));
        }
        for days in [i64::MIN, -1, 0, 366, i64::MAX] {
            assert!(check_days(days).is_err());
        }
    }

    #[test]
    fn api_key_format_and_hash() {
        let key = generate_api_key();
        assert!(key.starts_with("sk_") && key.len() == 35);
        assert_ne!(key, generate_api_key());
        assert_eq!(hash(&key).len(), 64);
        assert_eq!(hash(&key), hash(&key));
    }

    #[test]
    fn api_key_permissions_default_to_none() {
        for raw in [None, Some(""), Some("not-json")] {
            assert!(parse_permissions(raw).is_empty());
        }
        assert_eq!(
            parse_permissions(Some("[\"openai.inference\"]")),
            [ApiKeyPermission::OpenaiInference]
        );
    }

    #[test]
    fn api_key_audit_values_hold_no_secret() {
        let audit = snapshot().audit().to_string();
        assert!(!audit.contains("hash") && !audit.contains("sk_"));
    }
}
