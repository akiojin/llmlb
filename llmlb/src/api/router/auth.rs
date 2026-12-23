//! 認証・アカウント管理（ログイン/ユーザー/APIキー/登録申請）のルート

use crate::api::{api_keys, auth, organizations as org, registration_requests, users};
use crate::common::auth::{ApiKeyPermission, UserRole};
use crate::AppState;
use axum::{
    middleware,
    routing::{delete, get, post, put},
    Router,
};

/// `/api` 配下の認証・アカウント管理ルート
pub(super) fn routes(state: &AppState) -> Router<AppState> {
    // JWTが必要な認証ルート（ログイン以外）
    let auth_routes = Router::new()
        .route("/auth/me", get(auth::me))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/change-password", put(auth::change_password))
        .layer(middleware::from_fn(
            crate::auth::middleware::csrf_protect_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::auth::middleware::require_jwt_auth_middleware,
        ));

    // Organization administration never accepts API keys.
    let membership = Router::new()
        .route("/me/organizations", get(org::mine))
        .route("/me/invitations/{id}/accept", post(org::accept))
        .route("/organizations/{id}/members", get(org::members))
        .route(
            "/organizations/{id}/members/{user_id}",
            put(org::change_role).delete(org::remove_member),
        )
        .route("/organizations/{id}/invitations", post(org::invite))
        .route(
            "/organizations/{id}/invitations/{invite_id}",
            delete(org::cancel),
        )
        .layer(middleware::from_fn(
            crate::auth::middleware::require_password_changed_middleware,
        ))
        .layer(middleware::from_fn(
            crate::auth::middleware::csrf_protect_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::auth::middleware::require_jwt_auth_middleware,
        ));

    let organizations = Router::new()
        // Registration decisions require an authenticated global admin, never delegated keys.
        .route(
            "/registration-requests/{id}/approve",
            post(registration_requests::approve),
        )
        .route(
            "/registration-requests/{id}",
            delete(registration_requests::reject),
        )
        .route("/organizations/{id}/archive", post(org::archive))
        .route("/organizations/{id}/restore", post(org::restore))
        .route(
            "/organizations",
            get(crate::api::organizations::list).post(crate::api::organizations::create),
        )
        .route("/organizations/{id}", get(org::detail).put(org::rename))
        .layer(middleware::from_fn(
            crate::auth::middleware::require_admin_role_middleware,
        ))
        .layer(middleware::from_fn(
            crate::auth::middleware::require_password_changed_middleware,
        ))
        .layer(middleware::from_fn(
            crate::auth::middleware::csrf_protect_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::auth::middleware::require_jwt_auth_middleware,
        ));

    // 管理系API（運用/自動化向け）
    //
    // 許可される認証:
    // - JWT (admin role)
    // - APIキー (必要な permissions を保有)
    //
    // NOTE: /api/dashboard/* は管理UI向けのため JWT のみ（APIキー不可）
    let users_routes = Router::new()
        .route("/users", get(users::list_users).post(users::create_user))
        .route("/registration-requests", get(registration_requests::list))
        .route(
            "/users/{id}",
            put(users::update_user).delete(users::delete_user),
        )
        .layer(middleware::from_fn(
            crate::auth::middleware::require_password_changed_middleware,
        ))
        .layer(middleware::from_fn(
            crate::auth::middleware::csrf_protect_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            crate::auth::middleware::JwtOrApiKeyPermissionConfig {
                app_state: state.clone(),
                required_permission: ApiKeyPermission::UsersManage,
                jwt_required_role: Some(UserRole::Admin),
                api_key_role: UserRole::Admin,
            },
            crate::auth::middleware::jwt_or_api_key_permission_middleware,
        ));

    // ユーザー自身のAPIキー管理（JWTのみ）
    let my_api_keys_routes = Router::new()
        .route(
            "/me/api-keys",
            get(api_keys::list_api_keys).post(api_keys::create_api_key),
        )
        .route(
            "/me/api-keys/{id}",
            put(api_keys::update_api_key).delete(api_keys::delete_api_key),
        )
        .layer(middleware::from_fn(
            crate::auth::middleware::require_password_changed_middleware,
        ))
        .layer(middleware::from_fn(
            crate::auth::middleware::csrf_protect_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::auth::middleware::require_jwt_auth_middleware,
        ));

    Router::new()
        // 認証エンドポイント（ログインは認証不要）
        .route("/auth/login", post(auth::login))
        .route("/auth/register", post(auth::register))
        .route("/auth/forgot-password", post(auth::forgot_password))
        .route("/auth/reset-password", post(auth::reset_password))
        .merge(auth_routes)
        .merge(organizations)
        .merge(membership)
        .route("/auth/accept-invitation", post(org::join))
        .merge(users_routes)
        .merge(my_api_keys_routes)
}
