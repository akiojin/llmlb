//! 公開URLの設定 API（Issue #1047、admin のみ）

use crate::api::error::AppError;
use crate::common::auth::Claims;
use crate::common::error::{CommonError, LbError};
use crate::db::settings::SettingsStorage;
use crate::notifications::config::KEY_PASSWORD_RESET_LAST_ERROR;
use crate::notifications::password_reset::password_reset_status;
use crate::notifications::public_url::{load_public_url, parse_public_url, KEY_PUBLIC_URL};
use crate::notifications::{load_settings, NotificationStatus, SmtpCredentials};
use crate::AppState;
use axum::{extract::State, Extension, Json};
use serde::{Deserialize, Serialize};

/// GET / PUT /api/dashboard/public-url のレスポンス
#[derive(Debug, Serialize)]
pub struct PublicUrlResponse {
    /// 公開URL（未設定なら `null`）
    pub public_url: Option<String>,
    /// 再設定のリンクをメールで送れるか。送れない場合は理由付き
    pub password_reset: NotificationStatus,
    /// 再設定メールの直近の送信失敗（直近が成功なら `null`）
    pub last_error: Option<String>,
}

/// PUT /api/dashboard/public-url のリクエストボディ
#[derive(Debug, Deserialize)]
pub struct PublicUrlUpdate {
    /// 公開URL。`null` または空文字で未設定に戻す
    pub public_url: Option<String>,
}

async fn current(state: &AppState) -> Result<Json<PublicUrlResponse>, AppError> {
    let storage = SettingsStorage::new(state.db_pool.clone());
    let public_url = load_public_url(&state.db_pool).await.map_err(AppError)?;
    let loaded = load_settings(&storage).await.map_err(AppError)?;
    let last_error = storage
        .get_setting(KEY_PASSWORD_RESET_LAST_ERROR)
        .await
        .map_err(AppError)?
        .filter(|error| !error.is_empty());
    Ok(Json(PublicUrlResponse {
        password_reset: password_reset_status(
            &loaded,
            &SmtpCredentials::from_env(),
            public_url.as_deref(),
        ),
        public_url,
        last_error,
    }))
}

/// GET /api/dashboard/public-url - 公開URLと、再設定メールの状態の取得
pub async fn get_public_url(
    State(state): State<AppState>,
) -> Result<Json<PublicUrlResponse>, AppError> {
    current(&state).await
}

/// PUT /api/dashboard/public-url - 公開URLの変更（監査に残す）
pub async fn update_public_url(
    Extension(claims): Extension<Claims>,
    State(state): State<AppState>,
    Json(update): Json<PublicUrlUpdate>,
) -> Result<Json<PublicUrlResponse>, AppError> {
    let public_url = update
        .public_url
        .filter(|value| !value.trim().is_empty())
        .map(|value| parse_public_url(&value))
        .transpose()
        .map_err(|reason| AppError(LbError::Common(CommonError::Validation(reason.to_string()))))?;
    SettingsStorage::new(state.db_pool.clone())
        .set_audited(&claims.sub, KEY_PUBLIC_URL, None, public_url.as_deref())
        .await
        .map_err(AppError)?;
    current(&state).await
}
