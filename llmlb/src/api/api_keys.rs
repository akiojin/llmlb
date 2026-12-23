//! API key administration.
//!
//! Global administrators issue, list, change and revoke keys. Administrators of
//! an organization list its keys and stop the shared ones.

use super::error::AppError;
use super::organizations::{authorize, manage, write};
use crate::common::auth::{ApiKeyPermission, Claims};
use crate::common::error::{CommonError, LbError};
use crate::db::api_keys::{self, KeyKind, KeySnapshot, KeyState, NewKey, Scope};
use crate::AppState;
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Extension, Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

type Result<T> = std::result::Result<T, AppError>;

/// Everything a global administrator decides about a new key.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateApiKeyRequest {
    name: String,
    kind: KeyKind,
    user_id: Uuid,
    organization_id: Uuid,
    permissions: Vec<ApiKeyPermission>,
    expires_in_days: Option<i64>,
}

/// The changeable values of a key. Its attribution and permissions are not among them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateApiKeyRequest {
    name: Option<String>,
    expires_in_days: Option<i64>,
}

fn invalid(message: &str) -> AppError {
    AppError(LbError::Common(CommonError::Validation(message.into())))
}

fn conflict() -> AppError {
    AppError(LbError::Conflict("The API key is no longer active".into()))
}

fn missing() -> AppError {
    AppError(LbError::NotFound("API key not found".into()))
}

fn commit_error(error: sqlx::Error) -> AppError {
    AppError(LbError::Database(format!("Failed to commit: {error}")))
}

/// Map the status answers of the organization checks to error bodies.
pub(super) fn refused(status: StatusCode) -> AppError {
    AppError(match status {
        StatusCode::FORBIDDEN => LbError::Authorization("Admin access required".into()),
        StatusCode::NOT_FOUND => LbError::NotFound("Organization not found".into()),
        StatusCode::CONFLICT => LbError::Conflict("The name is already used".into()),
        StatusCode::BAD_REQUEST => {
            LbError::Common(CommonError::Validation("The input is not valid".into()))
        }
        _ => LbError::Database("The operation failed".into()),
    })
}

fn checked_name(name: &str) -> Result<&str> {
    match name.trim() {
        "" => Err(invalid("A name is required")),
        name => Ok(name),
    }
}

/// The columns both administrators see. An unreadable record is shown as unusable.
fn organization_view(key: &KeySnapshot) -> Value {
    json!({
        "id": key.id,
        "name": key.name,
        "key_prefix": key.key_prefix,
        "kind": key.kind,
        "user": key.user_id.as_ref().map(|id| json!({
            "id": id, "name": key.user_name, "service": key.user_service,
        })),
        "created_at": key.created_at,
        "expires_at": key.expires_at,
        "last_used_at": key.last_used_at,
        "state": key.state(Utc::now()).unwrap_or(KeyState::Unavailable),
        "permissions": key.permissions(),
    })
}

fn global_view(key: &KeySnapshot) -> Value {
    let mut view = organization_view(key);
    view["issuer"] = json!({"id": key.created_by, "name": key.issuer_name});
    view["organization"] = key.organization_id.as_ref().map_or(
        Value::Null,
        |id| json!({"id": id, "name": key.organization_name}),
    );
    view
}

/// GET /api/me/api-keys - every key, including those without an attribution.
pub async fn list_api_keys(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
) -> Result<Json<Value>> {
    let mut tx = state.db_pool.begin().await.map_err(commit_error)?;
    authorize(&mut tx, &claims).await.map_err(refused)?;
    let keys = api_keys::list(&mut *tx, None).await?;
    Ok(Json(
        json!({"api_keys": keys.iter().map(global_view).collect::<Vec<_>>()}),
    ))
}

/// POST /api/me/api-keys - issue a key. Its plaintext is in this response only.
pub async fn create_api_key(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Json(request): Json<CreateApiKeyRequest>,
) -> Result<impl IntoResponse> {
    let name = checked_name(&request.name)?;
    if request.permissions.is_empty() {
        return Err(invalid("At least one permission is required"));
    }
    let valid_days = request
        .expires_in_days
        .ok_or_else(|| invalid("An expiry of 1 to 365 days is required"))?;
    let mut tx = write(&state.db_pool).await.map_err(refused)?;
    authorize(&mut tx, &claims).await.map_err(refused)?;
    let (issued, plaintext) = api_keys::issue(
        &mut tx,
        &claims.sub,
        NewKey {
            name,
            kind: request.kind,
            user_id: request.user_id,
            organization_id: request.organization_id,
            permissions: &request.permissions,
            valid_days,
        },
    )
    .await?;
    tx.commit().await.map_err(commit_error)?;
    let mut view = global_view(&issued);
    view["key"] = json!(plaintext);
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(view),
    ))
}

/// PUT /api/me/api-keys/{id} - change the name or the validity of an active key.
pub async fn update_api_key(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateApiKeyRequest>,
) -> Result<Json<Value>> {
    let name = request.name.as_deref().map(checked_name).transpose()?;
    if name.is_none() && request.expires_in_days.is_none() {
        return Err(invalid("A name or an expiry is required"));
    }
    let mut tx = write(&state.db_pool).await.map_err(refused)?;
    authorize(&mut tx, &claims).await.map_err(refused)?;
    let current = api_keys::find(&mut *tx, &id.to_string())
        .await?
        .ok_or_else(missing)?;
    if matches!(
        current.state(Utc::now())?,
        KeyState::Revoked | KeyState::Expired
    ) {
        return Err(conflict());
    }
    let updated =
        api_keys::update(&mut tx, &claims.sub, current, name, request.expires_in_days).await?;
    tx.commit().await.map_err(commit_error)?;
    Ok(Json(global_view(&updated)))
}

/// DELETE /api/me/api-keys/{id} - revoke a key of either kind. Its record stays.
pub async fn delete_api_key(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode> {
    let id = id.to_string();
    let mut tx = write(&state.db_pool).await.map_err(refused)?;
    authorize(&mut tx, &claims).await.map_err(refused)?;
    if api_keys::find(&mut *tx, &id).await?.is_none() {
        return Err(missing());
    }
    if api_keys::revoke(&mut tx, &claims.sub, "revoke", Scope::Key(&id)).await? == 0 {
        return Err(conflict());
    }
    tx.commit().await.map_err(commit_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// GET /api/organizations/{id}/api-keys - the keys of one organization.
pub(crate) async fn list_organization_keys(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Path(organization): Path<String>,
) -> Result<Json<Value>> {
    let mut tx = state.db_pool.begin().await.map_err(commit_error)?;
    manage(&mut tx, &claims, &organization)
        .await
        .map_err(refused)?;
    let keys = api_keys::list(&mut *tx, Some(&organization)).await?;
    Ok(Json(
        json!({"api_keys": keys.iter().map(organization_view).collect::<Vec<_>>()}),
    ))
}

/// POST /api/organizations/{id}/api-keys/{key_id}/stop - stop an active shared key.
pub(crate) async fn stop_organization_key(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Path((organization, id)): Path<(String, String)>,
) -> Result<StatusCode> {
    let mut tx = write(&state.db_pool).await.map_err(refused)?;
    manage(&mut tx, &claims, &organization)
        .await
        .map_err(refused)?;
    let key = api_keys::find(&mut *tx, &id)
        .await?
        .filter(|key| key.organization_id.as_deref() == Some(&organization))
        .ok_or_else(missing)?;
    if !key.is_shared() {
        return Err(AppError(LbError::Authorization(
            "Only a global administrator can revoke a personal key".into(),
        )));
    }
    if key.state(Utc::now())? != KeyState::Active {
        return Err(conflict());
    }
    api_keys::revoke(&mut tx, &claims.sub, "stop", Scope::Key(&id)).await?;
    tx.commit().await.map_err(commit_error)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_requests_reject_unknown_fields() {
        let valid = json!({
            "name": "n", "kind": "shared", "user_id": Uuid::nil(),
            "organization_id": Uuid::nil(), "permissions": ["openai.inference"],
            "expires_in_days": 90
        });
        assert!(serde_json::from_value::<CreateApiKeyRequest>(valid.clone()).is_ok());
        for field in ["created_by", "expires_at", "scopes"] {
            let mut request = valid.clone();
            request[field] = json!("x");
            assert!(serde_json::from_value::<CreateApiKeyRequest>(request).is_err());
            assert!(serde_json::from_value::<UpdateApiKeyRequest>(json!({field: "x"})).is_err());
        }
    }

    #[test]
    fn api_key_name_is_trimmed_and_required() {
        assert_eq!(checked_name(" a ").unwrap(), "a");
        assert!(checked_name(" \t").is_err());
    }
}
