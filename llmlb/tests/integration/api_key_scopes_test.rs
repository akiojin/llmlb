//! Integration Test: APIキーのpermissions制御
//!
//! /api と /v1 の各エンドポイントで permissions が正しく強制されることを確認する。
//!
//! NOTE: NodeRegistry廃止（SPEC-e8e9326e）に伴い、EndpointRegistryベースに更新済み。

use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use llmlb::common::auth::{ApiKeyPermission, UserRole};
use serde_json::json;
use serial_test::serial;
use tower::ServiceExt;
use wiremock::{
    matchers::{method, path},
    Mock, MockServer, ResponseTemplate,
};

use crate::support;

async fn build_app() -> (Router, sqlx::SqlitePool) {
    // US-013: 認証は常に必須。テスト用 app は共通ヘルパーで構築する。
    let db_pool = support::lb::create_test_db_pool().await;
    let app = support::lb::build_test_router(db_pool.clone()).await;
    (app, db_pool)
}

async fn create_admin_user(db_pool: &sqlx::SqlitePool) -> uuid::Uuid {
    let password_hash = llmlb::auth::password::hash_password("password123").unwrap();
    let created =
        llmlb::db::users::create(db_pool, "admin", &password_hash, UserRole::Admin, false).await;
    if let Ok(user) = created {
        return user.id;
    }
    llmlb::db::users::find_by_username(db_pool, "admin")
        .await
        .unwrap()
        .unwrap()
        .id
}

async fn create_api_key(db_pool: &sqlx::SqlitePool, permissions: Vec<ApiKeyPermission>) -> String {
    let admin_id = create_admin_user(db_pool).await;
    let key_name = format!("test-key-{}", uuid::Uuid::new_v4());
    let api_key =
        crate::support::api_keys::unattributed(db_pool, &key_name, admin_id, None, permissions)
            .await
            .expect("create api key");
    api_key.key
}

#[tokio::test]
#[serial]
async fn v1_models_requires_auth_by_default() {
    // US-013: 認証は常に必須。未認証の /v1/models は 401。
    let (app, _db_pool) = build_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/v1/models")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[serial]
async fn invalid_client_key_is_rejected() {
    // US-013: 無効な API キーは 401（旧 optional モードのような無視はしない）。
    let (app, _db_pool) = build_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/v1/models")
                .header("authorization", "Bearer invalid-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[serial]
async fn jwt_identity_preserved_for_me_api_keys() {
    let (app, db_pool) = build_app().await;
    let admin_id = create_admin_user(&db_pool).await;
    let jwt = llmlb::auth::jwt::create_jwt(
        &admin_id.to_string(),
        UserRole::Admin,
        &support::lb::test_jwt_secret(),
        false,
        0,
    )
    .expect("create jwt");
    let key_name = format!("me-key-{}", uuid::Uuid::new_v4());
    let request = support::api_keys::request_for(&db_pool, "admin", &key_name).await;

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/me/api-keys")
                .header("authorization", format!("Bearer {}", jwt))
                .header("content-type", "application/json")
                .body(Body::from(request.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let api_keys: Vec<(String, String)> = sqlx::query_as("SELECT name,created_by FROM api_keys")
        .fetch_all(&db_pool)
        .await
        .expect("read issued keys");
    assert_eq!(api_keys, [(key_name, admin_id.to_string())]);
}

#[tokio::test]
#[serial]
async fn invalid_jwt_rejected_for_me_api_keys() {
    let (app, _db_pool) = build_app().await;
    let jwt = llmlb::auth::jwt::create_jwt(
        &uuid::Uuid::new_v4().to_string(),
        UserRole::Admin,
        "wrong-secret",
        false,
        0,
    )
    .expect("create jwt with wrong secret");

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/me/api-keys")
                .header("authorization", format!("Bearer {}", jwt))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[serial]
async fn endpoints_create_requires_endpoints_manage_permission() {
    let (app, db_pool) = build_app().await;

    let registry_key = create_api_key(&db_pool, vec![ApiKeyPermission::RegistryRead]).await;
    let openai_key = create_api_key(
        &db_pool,
        vec![
            ApiKeyPermission::OpenaiInference,
            ApiKeyPermission::OpenaiModelsRead,
        ],
    )
    .await;
    let endpoints_manage_key =
        create_api_key(&db_pool, vec![ApiKeyPermission::EndpointsManage]).await;

    let mock_server = MockServer::start().await;
    // 検出経路のタイムアウトを避けるため最小限のレスポンスを用意
    Mock::given(method("GET"))
        .and(path("/api/system"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&mock_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&mock_server)
        .await;
    // SPEC-93536000: 空のモデルリストは登録拒否されるため、少なくとも1つのモデルを返す
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "object": "list",
            "data": [{"id": "test-model", "object": "model"}]
        })))
        .mount(&mock_server)
        .await;

    let payload = json!({
        "name": "scope-endpoint",
        "base_url": format!("http://{}", mock_server.address()),
        "health_check_interval_secs": 30
    });

    // No API key -> 401
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/endpoints")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // Wrong scope -> 403
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/endpoints")
                .header("authorization", format!("Bearer {}", openai_key))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // registry.read -> 403 (endpoints.manage required)
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/endpoints")
                .header("authorization", format!("Bearer {}", registry_key))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // endpoints.manage -> 201
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/endpoints")
                .header("authorization", format!("Bearer {}", endpoints_manage_key))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
#[serial]
async fn v1_inference_requires_openai_inference_permission() {
    let (app, db_pool) = build_app().await;

    let registry_key = create_api_key(&db_pool, vec![ApiKeyPermission::RegistryRead]).await;
    let openai_key = create_api_key(&db_pool, vec![ApiKeyPermission::OpenaiInference]).await;

    let payload = json!({
        "model": "test-model",
        "messages": [
            {"role": "user", "content": "Hello"}
        ]
    });

    // Wrong scope -> 403
    let response = app
        .clone()
        .oneshot(support::lb::with_connect_info(
            Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header("authorization", format!("Bearer {}", registry_key))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // Correct scope -> authenticated (503 if no nodes)
    let response = app
        .oneshot(support::lb::with_connect_info(
            Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header("authorization", format!("Bearer {}", openai_key))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                .unwrap(),
        ))
        .await
        .unwrap();
    assert!(
        matches!(
            response.status(),
            StatusCode::SERVICE_UNAVAILABLE | StatusCode::OK | StatusCode::NOT_FOUND
        ),
        "expected authenticated response, got {}",
        response.status()
    );
}

#[tokio::test]
#[serial]
async fn dashboard_overview_requires_jwt() {
    let (app, db_pool) = build_app().await;
    let admin_id = create_admin_user(&db_pool).await;
    let jwt = llmlb::auth::jwt::create_jwt(
        &admin_id.to_string(),
        UserRole::Admin,
        &support::lb::test_jwt_secret(),
        false,
        0,
    )
    .expect("create jwt");

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/dashboard/overview")
                .header("authorization", format!("Bearer {}", jwt))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

/// 有効期限だけを指定し、テスト用シークレットで署名した管理者 JWT を作る
fn sign_admin_jwt_expiring_at(
    admin_id: uuid::Uuid,
    expires_at: chrono::DateTime<chrono::Utc>,
) -> String {
    let claims = llmlb::common::auth::Claims {
        sub: admin_id.to_string(),
        role: UserRole::Admin,
        exp: expires_at.timestamp() as usize,
        must_change_password: false,
        password_changed_at: 0,
    };

    jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(support::lb::test_jwt_secret().as_bytes())
            .expect("valid test signing key"),
    )
    .expect("sign jwt")
}

async fn dashboard_overview_status(app: &Router, header: (&str, String)) -> StatusCode {
    app.clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/dashboard/overview")
                .header(header.0, header.1)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

/// SPEC #585 FR-028 CP-3: 期限切れ JWT はダッシュボード API で拒否される
#[tokio::test]
#[serial]
async fn dashboard_overview_rejects_expired_jwt() {
    let (app, db_pool) = build_app().await;
    let admin_id = create_admin_user(&db_pool).await;
    let now = chrono::Utc::now();
    let valid = sign_admin_jwt_expiring_at(admin_id, now + chrono::Duration::hours(1));
    let expired = sign_admin_jwt_expiring_at(admin_id, now - chrono::Duration::hours(1));

    // 対照: 有効期限以外が同一のトークンは通る（拒否の理由が期限切れだけであることを示す）
    assert_eq!(
        dashboard_overview_status(&app, ("authorization", format!("Bearer {valid}"))).await,
        StatusCode::OK
    );

    assert_eq!(
        dashboard_overview_status(&app, ("authorization", format!("Bearer {expired}"))).await,
        StatusCode::UNAUTHORIZED,
        "an expired JWT in the Authorization header must be rejected"
    );
    // ブラウザが使う経路（ログインが発行する JWT cookie）でも同じく拒否される
    let cookie = format!("{}={expired}", llmlb::auth::DASHBOARD_JWT_COOKIE);
    assert_eq!(
        dashboard_overview_status(&app, ("cookie", cookie)).await,
        StatusCode::UNAUTHORIZED,
        "an expired JWT in the dashboard cookie must be rejected"
    );
}

#[tokio::test]
#[serial]
async fn api_models_requires_registry_read_permission() {
    let (app, db_pool) = build_app().await;

    let registry_key = create_api_key(&db_pool, vec![ApiKeyPermission::RegistryRead]).await;
    let openai_key = create_api_key(&db_pool, vec![ApiKeyPermission::OpenaiInference]).await;

    // No API key -> 401
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/models")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // Wrong scope -> 403
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/models")
                .header("authorization", format!("Bearer {}", openai_key))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // Correct permission -> 200
    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/models")
                .header("authorization", format!("Bearer {}", registry_key))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
#[serial]
async fn v1_models_requires_openai_models_read_permission() {
    let (app, db_pool) = build_app().await;

    let inference_key = create_api_key(&db_pool, vec![ApiKeyPermission::OpenaiInference]).await;
    let models_key = create_api_key(&db_pool, vec![ApiKeyPermission::OpenaiModelsRead]).await;

    // Wrong scope -> 403
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/v1/models")
                .header("authorization", format!("Bearer {}", inference_key))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // Correct scope -> 200
    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/v1/models")
                .header("authorization", format!("Bearer {}", models_key))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}
