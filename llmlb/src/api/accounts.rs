//! Account decisions reserved to a signed-in global administrator: disabling an
//! account and creating a service account. Delegated keys cannot make them.

use super::api_keys::refused;
use super::error::AppError;
use super::organizations::{self, authorize, names, write};
use super::users::UserResponse;
use crate::common::auth::Claims;
use crate::common::error::{CommonError, LbError};
use crate::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

type Result<T> = std::result::Result<T, AppError>;

fn commit_error(error: sqlx::Error) -> AppError {
    AppError(LbError::Database(format!("Failed to commit: {error}")))
}

/// POST /api/users/{id}/disable
pub(crate) async fn disable(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode> {
    let mut tx = write(&state.db_pool).await.map_err(refused)?;
    authorize(&mut tx, &claims).await.map_err(refused)?;
    crate::db::users::disable(&mut tx, id, &claims.sub).await?;
    tx.commit().await.map_err(commit_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// A service account and the organizations its keys may belong to.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateServiceAccount {
    name: String,
    organization_ids: Vec<Uuid>,
}

/// POST /api/service-accounts
pub(crate) async fn create_service(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Json(input): Json<CreateServiceAccount>,
) -> Result<(StatusCode, Json<Value>)> {
    let invalid =
        |message: &str| AppError(LbError::Common(CommonError::Validation(message.into())));
    let (name, _) = names(&input.name).map_err(refused)?;
    if name.contains('@') {
        // An address could later be invited or requested as a sign-in name.
        return Err(invalid("A service account name cannot be an email address"));
    }
    if input.organization_ids.is_empty() {
        return Err(invalid("At least one organization is required"));
    }
    let organizations: Vec<String> = input.organization_ids.iter().map(Uuid::to_string).collect();
    let mut tx = write(&state.db_pool).await.map_err(refused)?;
    authorize(&mut tx, &claims).await.map_err(refused)?;
    let user = crate::db::users::insert_service(&mut tx, name, &organizations, &claims.sub).await?;
    for organization in &organizations {
        organizations::add_service(&mut tx, organization, &user.id.to_string(), &claims.sub)
            .await
            .map_err(refused)?;
    }
    tx.commit().await.map_err(commit_error)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"user": UserResponse::from(user)})),
    ))
}
