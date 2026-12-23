//! Append-only audit record of changes to API keys, accounts and settings (AUD-001 FR-012).
//!
//! Written in the transaction of the change it describes. There is no reader
//! here: usage history and reports must never consult this table.

use crate::common::error::LbError;
use serde_json::Value;
use sqlx::SqliteConnection;

pub(crate) enum Target<'a> {
    ApiKey {
        id: &'a str,
        organization_id: Option<&'a str>,
    },
    User(&'a str),
    Setting(&'a str),
}

/// Record a change. The values must not contain a credential or its hash.
pub(crate) async fn record(
    db: &mut SqliteConnection,
    actor: &str,
    target: Target<'_>,
    action: &str,
    before: Option<Value>,
    after: Value,
) -> Result<(), LbError> {
    let (kind, id, organization) = match target {
        Target::ApiKey {
            id,
            organization_id,
        } => ("api_key", id, organization_id),
        Target::User(id) => ("user", id, None),
        Target::Setting(key) => ("setting", key, None),
    };
    sqlx::query(
        "INSERT INTO management_events
         (occurred_at,actor_id,target_type,target_id,organization_id,action,before_json,after_json)
         VALUES(?,?,?,?,?,?,?,?)",
    )
    .bind(chrono::Utc::now().to_rfc3339())
    .bind(actor)
    .bind(kind)
    .bind(id)
    .bind(organization)
    .bind(action)
    .bind(before.map(|value| value.to_string()))
    .bind(after.to_string())
    .execute(db)
    .await
    .map_err(|error| LbError::Database(format!("Failed to record the change: {error}")))?;
    Ok(())
}
