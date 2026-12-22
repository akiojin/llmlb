//! 管理者の登録申請一覧・承認・却下 API。

use super::{
    error::{AppError, HandlerError},
    users::UserResponse,
};
use crate::{common::auth::UserRole, db::registration_requests, AppState};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use uuid::Uuid;

/// 管理者が指定する承認リクエスト。
#[derive(Debug, serde::Deserialize)]
pub struct ApproveRequest {
    /// 承認者が明示的に選ぶロール。
    pub role: UserRole,
    /// Initial organization and its local role are assigned together.
    pub organization_id: Option<Uuid>,
    /// Organization administrator or member, independent of system role.
    pub organization_role: Option<String>,
}

/// GET /api/registration-requests - 未処理の申請一覧。
pub async fn list(
    State(state): State<AppState>,
) -> Result<Json<Vec<registration_requests::RegistrationRequest>>, HandlerError> {
    Ok(Json(
        registration_requests::list(&state.db_pool)
            .await
            .map_err(AppError)?,
    ))
}

/// POST /api/registration-requests/{id}/approve - ロールを指定して承認。
pub async fn approve(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    axum::Extension(actor): axum::Extension<crate::common::auth::Claims>,
    Json(request): Json<ApproveRequest>,
) -> Result<(StatusCode, Json<UserResponse>), HandlerError> {
    use super::organizations;
    use axum::response::IntoResponse;
    let db_error = |_| StatusCode::INTERNAL_SERVER_ERROR.into_response();
    let mut tx = state
        .db_pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(db_error)?;
    organizations::authorize(&mut tx, &actor)
        .await
        .map_err(IntoResponse::into_response)?;
    let user = registration_requests::approve_in(&mut tx, id, request.role)
        .await
        .map_err(AppError)?;
    match (request.organization_id, request.organization_role) {
        (Some(org), Some(role)) => organizations::add_member(
            &mut tx,
            &org.to_string(),
            &user.id.to_string(),
            &role,
            &actor.sub,
        )
        .await
        .map_err(IntoResponse::into_response)?,
        (None, None) => {
            // Preserve bootstrap approval on installations without any organizations.
            let configured: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM organizations)")
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
            if configured {
                return Err(StatusCode::BAD_REQUEST.into_response().into());
            }
        }
        _ => return Err(StatusCode::BAD_REQUEST.into_response().into()),
    }
    tx.commit().await.map_err(db_error)?;
    Ok((StatusCode::CREATED, Json(UserResponse::from(user))))
}

/// DELETE /api/registration-requests/{id} - 未処理の申請を却下。
pub async fn reject(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, HandlerError> {
    registration_requests::reject(&state.db_pool, id)
        .await
        .map_err(AppError)?;
    Ok(StatusCode::NO_CONTENT)
}
