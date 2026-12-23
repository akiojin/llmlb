// T047-T049: 認証ミドルウェア実装

use crate::api::error::HandlerError;
use crate::common::auth::{ApiKeyPermission, Claims, UserRole};
use crate::common::error::LbError;
use crate::db::api_keys::KeyState;
use crate::AppState;
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use jsonwebtoken::decode_header;
use serde_json::json;
use std::str::FromStr;
use uuid::Uuid;

#[cfg(debug_assertions)]
const DEBUG_API_KEY_ALL: &str = "sk_debug";
#[cfg(debug_assertions)]
const DEBUG_API_KEY_RUNTIME: &str = "sk_debug_runtime";
#[cfg(debug_assertions)]
const DEBUG_API_KEY_API: &str = "sk_debug_api";
#[cfg(debug_assertions)]
const DEBUG_API_KEY_ADMIN: &str = "sk_debug_admin";

#[cfg(debug_assertions)]
fn debug_api_key_permissions(
    request_key: &str,
) -> Option<Vec<crate::common::auth::ApiKeyPermission>> {
    match request_key {
        DEBUG_API_KEY_ALL => Some(crate::common::auth::ApiKeyPermission::all()),
        DEBUG_API_KEY_RUNTIME => Some(vec![crate::common::auth::ApiKeyPermission::RegistryRead]),
        DEBUG_API_KEY_API => Some(vec![
            crate::common::auth::ApiKeyPermission::OpenaiInference,
            crate::common::auth::ApiKeyPermission::OpenaiModelsRead,
        ]),
        DEBUG_API_KEY_ADMIN => Some(crate::common::auth::ApiKeyPermission::all()),
        _ => None,
    }
}

#[cfg(not(debug_assertions))]
fn debug_api_key_permissions(
    _request_key: &str,
) -> Option<Vec<crate::common::auth::ApiKeyPermission>> {
    None
}

/// APIキーの利用アカウントと帰属組織
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyAttribution {
    /// 利用アカウントのユーザーID
    pub user_id: Uuid,
    /// 帰属組織のID
    pub organization_id: String,
}

/// APIキー認証済みのコンテキスト
#[derive(Debug, Clone)]
pub struct ApiKeyAuthContext {
    /// APIキーID
    pub id: Uuid,
    /// APIキー発行者のユーザーID
    pub created_by: Uuid,
    /// 利用アカウントと帰属組織。帰属を記録する前に発行されたキーは `None`
    pub attribution: Option<KeyAttribution>,
    /// 発行者がいまも管理操作を委任できるか
    pub delegated: bool,
    /// APIキーの権限一覧
    pub permissions: Vec<crate::common::auth::ApiKeyPermission>,
    /// APIキーの有効期限
    pub expires_at: Option<DateTime<Utc>>,
}

fn has_permission(
    permissions: &[crate::common::auth::ApiKeyPermission],
    required: crate::common::auth::ApiKeyPermission,
) -> bool {
    permissions.contains(&required)
}

fn token_looks_like_jwt(token: &str) -> bool {
    let mut parts = token.split('.');
    let (first, second, third, extra) = (parts.next(), parts.next(), parts.next(), parts.next());
    if extra.is_some() {
        return false;
    }
    if matches!((first, second, third), (Some(a), Some(b), Some(c)) if !a.is_empty() && !b.is_empty() && !c.is_empty())
    {
        return decode_header(token).is_ok();
    }
    false
}

fn extract_jwt_from_headers(headers: &HeaderMap) -> Option<String> {
    if let Some(auth_header) = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
    {
        if let Some(token) = auth_header.strip_prefix("Bearer ") {
            if token_looks_like_jwt(token) {
                return Some(token.to_string());
            }
        }
    }
    extract_jwt_cookie(headers)
}

fn verify_jwt_claims(token: &str, jwt_secret: &str) -> Result<Claims, HandlerError> {
    crate::auth::jwt::verify_jwt(token, jwt_secret).map_err(|e| {
        tracing::warn!("JWT verification failed: {}", e);
        (StatusCode::UNAUTHORIZED, format!("Invalid token: {}", e))
            .into_response()
            .into()
    })
}

pub(crate) fn extract_jwt_cookie(headers: &HeaderMap) -> Option<String> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some(value) =
            trimmed.strip_prefix(&format!("{}=", crate::auth::DASHBOARD_JWT_COOKIE))
        {
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

pub(crate) fn extract_csrf_cookie(headers: &HeaderMap) -> Option<String> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some(value) =
            trimmed.strip_prefix(&format!("{}=", crate::auth::DASHBOARD_CSRF_COOKIE))
        {
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn method_requires_csrf(method: &axum::http::Method) -> bool {
    matches!(
        *method,
        axum::http::Method::POST
            | axum::http::Method::PUT
            | axum::http::Method::PATCH
            | axum::http::Method::DELETE
    )
}

fn expected_origin(headers: &HeaderMap) -> Option<String> {
    let host_raw = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|value| value.to_str().ok())?;
    let host = host_raw
        .split(',')
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let proto_raw = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("http");
    let proto = proto_raw
        .split(',')
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("http");
    Some(format!("{}://{}", proto, host))
}

fn origin_or_referer(headers: &HeaderMap) -> Option<String> {
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        return Some(origin.to_string());
    }
    let referer = headers
        .get(header::REFERER)
        .and_then(|value| value.to_str().ok())?;
    if let Some((scheme, rest)) = referer.split_once("://") {
        let host = rest.split('/').next().unwrap_or_default();
        if !host.is_empty() {
            return Some(format!("{}://{}", scheme, host));
        }
    }
    None
}

fn origin_matches(headers: &HeaderMap) -> bool {
    let expected = match expected_origin(headers) {
        Some(value) => value,
        None => return false,
    };
    let provided = match origin_or_referer(headers) {
        Some(value) => value,
        None => return false,
    };
    match (
        normalize_origin_for_compare(&provided),
        normalize_origin_for_compare(&expected),
    ) {
        (Some(provided), Some(expected)) => provided == expected,
        _ => false,
    }
}

fn normalize_origin_for_compare(origin: &str) -> Option<(String, String, u16)> {
    let (scheme, rest) = origin.split_once("://")?;
    let authority = rest.split('/').next()?.trim();
    if authority.is_empty() {
        return None;
    }
    let authority = axum::http::uri::Authority::from_str(authority).ok()?;
    let scheme = scheme.trim().to_ascii_lowercase();
    let host = authority.host().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let port = authority
        .port_u16()
        .or_else(|| default_port_for_scheme(&scheme))?;
    Some((scheme, host, port))
}

fn default_port_for_scheme(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    }
}

fn request_is_secure(headers: &HeaderMap) -> bool {
    if let Some(proto) = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
    {
        if proto.eq_ignore_ascii_case("https") {
            return true;
        }
    }
    if let Some(forwarded) = headers
        .get("forwarded")
        .and_then(|value| value.to_str().ok())
    {
        let lowered = forwarded.to_ascii_lowercase();
        if lowered.contains("proto=https") {
            return true;
        }
    }
    false
}

fn response_sets_csrf_cookie(response: &Response) -> bool {
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| value.starts_with(crate::auth::DASHBOARD_CSRF_COOKIE))
}

const KEY_CHECK_UNAVAILABLE: &str = "API key verification is unavailable";

/// Why a key was not accepted. A state that cannot be read is not "invalid".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyRefusal {
    Invalid,
    Unavailable,
}

impl From<KeyRefusal> for HandlerError {
    fn from(refusal: KeyRefusal) -> Self {
        match refusal {
            KeyRefusal::Invalid => (StatusCode::UNAUTHORIZED, "Invalid API key"),
            KeyRefusal::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, KEY_CHECK_UNAVAILABLE),
        }
        .into_response()
        .into()
    }
}

/// Accept a key by the state of the key, its account, organization and membership
/// at this moment. Nothing is cached between requests.
async fn authenticate_api_key(
    pool: &sqlx::SqlitePool,
    api_key: &str,
) -> Result<ApiKeyAuthContext, KeyRefusal> {
    if let Some(permissions) = debug_api_key_permissions(api_key) {
        tracing::warn!("Authenticated via debug API key (debug build only)");
        return Ok(ApiKeyAuthContext {
            id: Uuid::nil(),
            created_by: Uuid::nil(),
            attribution: None,
            delegated: true,
            permissions,
            expires_at: None,
        });
    }

    let unavailable = |error: LbError| {
        tracing::error!("API key verification failed: {error}");
        KeyRefusal::Unavailable
    };
    let parse_id = |id: &str| Uuid::parse_str(id).map_err(|_| KeyRefusal::Unavailable);
    let key = crate::db::api_keys::find_by_plaintext(pool, api_key)
        .await
        .map_err(unavailable)?
        .ok_or(KeyRefusal::Invalid)?;
    let now = Utc::now();
    if key.state(now).map_err(unavailable)? != KeyState::Active {
        return Err(KeyRefusal::Invalid);
    }
    crate::db::api_keys::touch(pool, &key, now);
    let attribution = match (&key.user_id, &key.organization_id) {
        (Some(user), Some(organization)) => Some(KeyAttribution {
            user_id: parse_id(user)?,
            organization_id: organization.clone(),
        }),
        _ => None,
    };
    Ok(ApiKeyAuthContext {
        id: parse_id(&key.id)?,
        created_by: parse_id(&key.created_by)?,
        attribution,
        delegated: key.delegated(),
        permissions: key.permissions(),
        expires_at: key.expires_at().map_err(unavailable)?,
    })
}

fn extract_api_key(request: &Request) -> Result<String, HandlerError> {
    if let Some(api_key) = request
        .headers()
        .get("X-API-Key")
        .and_then(|h| h.to_str().ok())
    {
        return Ok(api_key.to_string());
    }

    if let Some(auth_header) = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
    {
        if let Some(token) = auth_header.strip_prefix("Bearer ") {
            return Ok(token.to_string());
        }
        return Err((
            StatusCode::UNAUTHORIZED,
            "Invalid Authorization header format. Expected 'Bearer <token>'".to_string(),
        )
            .into_response()
            .into());
    }

    Err((
        StatusCode::UNAUTHORIZED,
        "Missing X-API-Key header or Authorization header".to_string(),
    )
        .into_response()
        .into())
}

/// Authorization ヘッダー（Bearer）または JWT Cookie からトークンを取り出す。無ければ 401。
fn extract_bearer_or_cookie_token(headers: &HeaderMap) -> Result<String, HandlerError> {
    if let Some(auth_header) = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
    {
        return auth_header
            .strip_prefix("Bearer ")
            .map(str::to_string)
            .ok_or_else(|| {
                (
                    StatusCode::UNAUTHORIZED,
                    "Invalid Authorization header format".to_string(),
                )
                    .into_response()
                    .into()
            });
    }
    if let Some(cookie_token) = extract_jwt_cookie(headers) {
        return Ok(cookie_token);
    }
    Err((
        StatusCode::UNAUTHORIZED,
        "Missing Authorization header or JWT cookie".to_string(),
    )
        .into_response()
        .into())
}

/// パスワード変更/リセット後の旧 JWT セッションを無効化する。
///
/// token の `password_changed_at` が DB の現在値より小さい場合は 401 を返す
/// （= パスワードが変更/リセットされた後に発行前のトークンが使われている）。
/// 現在のアカウントが存在し、発行時の権限と一致する場合だけセッションを許可する。
pub(crate) async fn enforce_session_not_revoked(
    pool: &sqlx::SqlitePool,
    claims: &Claims,
) -> Result<(), HandlerError> {
    let user_id =
        uuid::Uuid::parse_str(&claims.sub).map_err(|_| StatusCode::UNAUTHORIZED.into_response())?;
    #[cfg(debug_assertions)]
    if user_id.is_nil() {
        return Ok(());
    }
    match crate::db::users::find_by_id(pool, user_id).await {
        Ok(Some(user))
            if !user.disabled && claims.password_changed_at >= user.password_changed_at =>
        {
            if claims.role != user.role
                || (user.must_change_password && !claims.must_change_password)
            {
                return Err(StatusCode::FORBIDDEN.into_response().into());
            }
            Ok(())
        }
        Ok(_) => Err(StatusCode::UNAUTHORIZED.into_response().into()),
        Err(_) => Err(StatusCode::SERVICE_UNAVAILABLE.into_response().into()),
    }
}

/// JWT認証ミドルウェア
///
/// Authorization ヘッダーまたは Cookie からトークンを抽出して JWT 検証を行う。
pub async fn jwt_auth_middleware(
    State(jwt_secret): State<String>,
    mut request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    // AuthorizationヘッダーまたはCookieからトークンを取得
    let token = extract_bearer_or_cookie_token(request.headers())?;

    // JWTを検証
    let claims = verify_jwt_claims(&token, &jwt_secret)?;

    // 検証済みのClaimsをrequestの拡張データに格納
    let claims_for_response = claims.clone();
    request.extensions_mut().insert(claims);

    // 次のミドルウェア/ハンドラーに進む
    let mut response = next.run(request).await;
    // 監査ログミドルウェア (SPEC-8301d106) がresponse extensionsからアクター情報を取得
    response.extensions_mut().insert(claims_for_response);
    Ok(response)
}

/// JWT認証を必須とするミドルウェア（US-013: 認証必須化・匿名アクセス廃止）。
///
/// ダッシュボード/管理APIのルートで使用する。未認証リクエストは 401 を返す。
/// `AppState` から JWT secret を取り出して `jwt_auth_middleware` に委譲する。
pub async fn require_jwt_auth_middleware(
    State(app_state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    let token = extract_bearer_or_cookie_token(request.headers())?;
    let claims = verify_jwt_claims(&token, &app_state.auth.jwt_secret)?;
    // パスワード変更/リセット後の旧セッションを無効化する
    enforce_session_not_revoked(&app_state.db_pool, &claims).await?;

    let claims_for_response = claims.clone();
    request.extensions_mut().insert(claims);
    let mut response = next.run(request).await;
    // 監査ログミドルウェア (SPEC-8301d106) がresponse extensionsからアクター情報を取得
    response.extensions_mut().insert(claims_for_response);
    Ok(response)
}

/// JWT claims に admin ロールを要求するミドルウェア
pub async fn require_admin_role_middleware(
    request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    let claims = request.extensions().get::<Claims>().ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            "Missing authenticated user claims".to_string(),
        )
            .into_response()
    })?;

    if claims.role != UserRole::Admin {
        return Err((StatusCode::FORBIDDEN, "Admin access required".to_string())
            .into_response()
            .into());
    }

    Ok(next.run(request).await)
}

/// パスワード変更済みを要求するミドルウェア
///
/// JWTクレームの`must_change_password`が`true`の場合、403を返す。
/// `/auth/me`, `/auth/logout`, `/auth/change-password`は除外済み（ルート構成で分離）。
pub async fn require_password_changed_middleware(
    request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    let claims = request.extensions().get::<Claims>().ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            "Missing authenticated user claims".to_string(),
        )
            .into_response()
    })?;

    if claims.must_change_password {
        return Err((
            StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({"error": "password_change_required"})),
        )
            .into_response()
            .into());
    }

    Ok(next.run(request).await)
}

/// CookieベースのJWT認証時にCSRFトークンを要求するミドルウェア
pub async fn csrf_protect_middleware(
    request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    if !method_requires_csrf(request.method()) {
        return Ok(next.run(request).await);
    }

    let headers_snapshot = request.headers().clone();

    // ヘッダー認証（APIキー/Authorization）はCSRF対象外（CookieベースのJWT認証のみ保護する）
    if request.headers().contains_key(header::AUTHORIZATION)
        || request.headers().contains_key("X-API-Key")
    {
        return Ok(next.run(request).await);
    }

    let csrf_cookie = extract_csrf_cookie(request.headers()).ok_or_else(|| {
        (StatusCode::FORBIDDEN, "Missing CSRF cookie".to_string()).into_response()
    })?;
    let csrf_header = request
        .headers()
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| {
            (StatusCode::FORBIDDEN, "Missing CSRF header".to_string()).into_response()
        })?;

    if csrf_cookie != csrf_header {
        return Err((StatusCode::FORBIDDEN, "Invalid CSRF token".to_string())
            .into_response()
            .into());
    }

    if !origin_matches(request.headers()) {
        return Err((
            StatusCode::FORBIDDEN,
            "Origin validation failed".to_string(),
        )
            .into_response()
            .into());
    }

    let mut response = next.run(request).await;
    if response.status().is_success() && !response_sets_csrf_cookie(&response) {
        let new_token = crate::auth::generate_random_token(32);
        let secure = request_is_secure(&headers_snapshot);
        let cookie = crate::auth::build_csrf_cookie(&new_token, 86400, secure);
        response
            .headers_mut()
            .append(header::SET_COOKIE, cookie.parse().unwrap());
    }
    Ok(response)
}

/// APIキー認証ミドルウェア
///
/// X-API-KeyヘッダーまたはAuthorization: Bearer形式でキーを抽出してSHA-256で検証を行う
///
/// # Arguments
/// * `State(pool)` - データベース接続プール
/// * `request` - HTTPリクエスト
/// * `next` - 次のミドルウェア/ハンドラー
///
/// # Returns
/// * `Ok(Response)` - 認証成功
/// * `Err(Response)` - 認証失敗、401 Unauthorized
pub async fn api_key_auth_middleware(
    State(pool): State<sqlx::SqlitePool>,
    mut request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    let api_key = extract_api_key(&request)?;
    let auth_context = match authenticate_api_key(&pool, &api_key).await {
        Ok(context) => context,
        Err(KeyRefusal::Unavailable) if request.uri().path().starts_with("/v1/") => {
            return Err(crate::api::openai_util::openai_error_response(
                KEY_CHECK_UNAVAILABLE,
                StatusCode::SERVICE_UNAVAILABLE,
            )
            .into());
        }
        Err(refusal) => return Err(refusal.into()),
    };
    let auth_context_for_response = auth_context.clone();
    request.extensions_mut().insert(auth_context);

    let mut response = next.run(request).await;
    // 監査ログミドルウェア (SPEC-8301d106) がresponse extensionsからアクター情報を取得
    response.extensions_mut().insert(auth_context_for_response);
    Ok(response)
}

fn anthropic_error_response(
    status: StatusCode,
    error_type: impl Into<String>,
    message: impl Into<String>,
) -> Response {
    (
        status,
        Json(json!({
            "type": "error",
            "error": {
                "type": error_type.into(),
                "message": message.into()
            }
        })),
    )
        .into_response()
}

fn require_anthropic_version_header(request: &Request) -> Result<(), HandlerError> {
    let value = request
        .headers()
        .get("anthropic-version")
        .and_then(|header| header.to_str().ok())
        .map(str::trim);
    match value {
        Some(value) if !value.is_empty() => Ok(()),
        _ => Err(anthropic_error_response(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "Missing required header: anthropic-version",
        )
        .into()),
    }
}

/// Authenticate Anthropic-native `/v1/messages` requests and preserve Anthropic error shape.
pub async fn anthropic_api_key_auth_middleware(
    State(pool): State<sqlx::SqlitePool>,
    mut request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    require_anthropic_version_header(&request)?;

    let api_key = extract_api_key(&request).map_err(|_| {
        anthropic_error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_error",
            "Invalid or missing x-api-key",
        )
    })?;
    let auth_context =
        authenticate_api_key(&pool, &api_key)
            .await
            .map_err(|error| match error {
                KeyRefusal::Invalid => anthropic_error_response(
                    StatusCode::UNAUTHORIZED,
                    "authentication_error",
                    "Invalid or expired x-api-key",
                ),
                KeyRefusal::Unavailable => anthropic_error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "api_error",
                    KEY_CHECK_UNAVAILABLE,
                ),
            })?;
    let auth_context_for_response = auth_context.clone();
    request.extensions_mut().insert(auth_context);

    let mut response = next.run(request).await;
    response.extensions_mut().insert(auth_context_for_response);
    Ok(response)
}

/// APIキーの権限を要求するミドルウェア
pub async fn require_api_key_permission_middleware(
    State(required_permission): State<ApiKeyPermission>,
    request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    let auth_context = request
        .extensions()
        .get::<ApiKeyAuthContext>()
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                "Missing API key authentication".to_string(),
            )
                .into_response()
        })?;

    // Reading the registry is delegated administration, inference is not.
    let delegation_missing =
        required_permission == ApiKeyPermission::RegistryRead && !auth_context.delegated;
    if delegation_missing || !has_permission(&auth_context.permissions, required_permission) {
        return Err((
            StatusCode::FORBIDDEN,
            "Insufficient API key permission".to_string(),
        )
            .into_response()
            .into());
    }

    Ok(next.run(request).await)
}

/// Recheck the authenticated account on every inference request. Keys issued before
/// attribution use their creator and any active membership.
pub(crate) async fn require_inference_membership(
    State(pool): State<sqlx::SqlitePool>,
    request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    let (account, organization) = if let Some(key) = request.extensions().get::<ApiKeyAuthContext>()
    {
        // The built-in development key has no database principal.
        #[cfg(debug_assertions)]
        if key.id.is_nil() && key.created_by.is_nil() {
            return Ok(next.run(request).await);
        }
        // A key acts for the account it was issued to, in its organization only.
        match &key.attribution {
            Some(owner) => (
                owner.user_id.to_string(),
                Some(owner.organization_id.clone()),
            ),
            None => (key.created_by.to_string(), None),
        }
    } else if let Some(claims) = request.extensions().get::<Claims>() {
        // The debug login issues a signed administrator JWT without a database row.
        #[cfg(debug_assertions)]
        if claims.role == UserRole::Admin && claims.sub == Uuid::nil().to_string() {
            return Ok(next.run(request).await);
        }
        (claims.sub.clone(), None)
    } else {
        return Err(StatusCode::UNAUTHORIZED.into_response().into());
    };

    // TEN-002 AC-029: global administrators are not unaffiliated accounts.
    let allowed = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (
            SELECT 1 FROM users u WHERE u.id=?1 AND u.must_change_password=0
            AND u.disabled_at IS NULL
            AND ((?2 IS NULL AND u.role='admin') OR EXISTS (
                SELECT 1 FROM organization_memberships m
                JOIN organizations o ON o.id=m.organization_id
                WHERE m.user_id=u.id AND o.state='active' AND (?2 IS NULL OR o.id=?2)
            ))
        )",
    )
    .bind(account)
    .bind(organization)
    .fetch_one(&pool)
    .await;
    let (status, kind, message) = match allowed {
        Ok(true) => return Ok(next.run(request).await),
        Ok(false) => (
            StatusCode::FORBIDDEN,
            "permission_error",
            "Inference requires active membership",
        ),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            "api_error",
            "Inference authorization unavailable",
        ),
    };
    if request.uri().path() == "/v1/messages" {
        return Err(anthropic_error_response(status, kind, message).into());
    }
    if request.uri().path().starts_with("/v1/") {
        return Err(crate::api::openai_util::openai_error_response(message, status).into());
    }
    Err((status, message).into_response().into())
}

/// Require an API-key permission for Anthropic-native `/v1/messages` requests.
pub async fn require_anthropic_api_key_permission_middleware(
    State(required_permission): State<ApiKeyPermission>,
    request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    let auth_context = request
        .extensions()
        .get::<ApiKeyAuthContext>()
        .ok_or_else(|| {
            anthropic_error_response(
                StatusCode::UNAUTHORIZED,
                "authentication_error",
                "Missing API key authentication",
            )
        })?;

    if !has_permission(&auth_context.permissions, required_permission) {
        return Err(anthropic_error_response(
            StatusCode::FORBIDDEN,
            "permission_error",
            "Insufficient API key permission",
        )
        .into());
    }

    Ok(next.run(request).await)
}

/// JWTまたはAPIキー(permissions)で認証し、必要な権限を満たすことを要求するミドルウェア。
///
/// - JWTが存在する場合はJWTを優先（Authorization Bearer / Cookie）。
/// - APIキーは `X-API-Key` または `Authorization: Bearer sk_...` を許可。
///
/// NOTE:
/// - `jwt_required_role` が `Some(Admin)` の場合、JWTはadminのみ許可。
/// - APIキーは `required_permission` を必須とし、成功時に `api_key_role` で Claims を注入する。
#[derive(Clone)]
pub struct JwtOrApiKeyPermissionConfig {
    /// アプリケーション状態（DB/JWT secret 参照用）
    pub app_state: AppState,
    /// APIキーに要求する権限
    pub required_permission: ApiKeyPermission,
    /// JWTに要求するロール（Noneの場合は任意ロールを許可）
    pub jwt_required_role: Option<UserRole>,
    /// APIキー認証成功時に注入するClaimsのロール
    pub api_key_role: UserRole,
}

/// `JwtOrApiKeyPermissionConfig` に従って、JWTまたはAPIキーで認証・認可を行う。
pub async fn jwt_or_api_key_permission_middleware(
    State(config): State<JwtOrApiKeyPermissionConfig>,
    mut request: Request,
    next: Next,
) -> Result<Response, HandlerError> {
    // JWTがあれば優先
    if let Some(token) = extract_jwt_from_headers(request.headers()) {
        let claims = verify_jwt_claims(&token, &config.app_state.auth.jwt_secret)?;
        // パスワード変更/リセット後の旧セッションを無効化する
        enforce_session_not_revoked(&config.app_state.db_pool, &claims).await?;

        if let Some(required_role) = config.jwt_required_role {
            if claims.role != required_role {
                return Err((StatusCode::FORBIDDEN, "Admin access required".to_string())
                    .into_response()
                    .into());
            }
        }

        let claims_for_response = claims.clone();
        request.extensions_mut().insert(claims);
        let mut response = next.run(request).await;
        // 監査ログミドルウェア (SPEC-8301d106) がresponse extensionsからアクター情報を取得
        response.extensions_mut().insert(claims_for_response);
        return Ok(response);
    }

    // JWTがない/無効ならAPIキーで認証
    let api_key = extract_api_key(&request)?;
    let auth_context = authenticate_api_key(&config.app_state.db_pool, &api_key).await?;

    if !auth_context.delegated {
        return Err((
            StatusCode::FORBIDDEN,
            "The issuer of this API key can no longer delegate administration".to_string(),
        )
            .into_response()
            .into());
    }

    if !has_permission(&auth_context.permissions, config.required_permission) {
        let permission_str = serde_json::to_string(&config.required_permission)
            .unwrap_or_else(|_| "\"unknown\"".to_string());
        let permission_str = permission_str.trim_matches('"');
        return Err((
            StatusCode::FORBIDDEN,
            format!("Missing required permission: {}", permission_str),
        )
            .into_response()
            .into());
    }

    // APIキーの発行者の情報でClaimsを構築
    let exp = auth_context
        .expires_at
        .map(|dt| dt.timestamp() as usize)
        .unwrap_or_else(|| (Utc::now() + chrono::Duration::hours(24)).timestamp() as usize);
    let claims = Claims {
        sub: auth_context.created_by.to_string(),
        role: config.api_key_role,
        exp,
        must_change_password: false,
        password_changed_at: 0,
    };
    let claims_for_response = claims.clone();
    let auth_context_for_response = auth_context.clone();
    request.extensions_mut().insert(claims);
    request.extensions_mut().insert(auth_context);

    let mut response = next.run(request).await;
    // 監査ログミドルウェア (SPEC-8301d106) がresponse extensionsからアクター情報を取得
    response.extensions_mut().insert(claims_for_response);
    response.extensions_mut().insert(auth_context_for_response);
    Ok(response)
}

// SPEC-e8e9326e: APIキー or ノードトークン認証ミドルウェアは廃止されました
// api_key_or_node_token_auth_middleware と node_token_auth_middleware は削除されました
// 新しい実装は POST /api/endpoints を使用してください

#[cfg(test)]
mod tests;
