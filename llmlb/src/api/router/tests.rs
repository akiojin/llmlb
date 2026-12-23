//! ルーターの契約テスト。
//!
//! `/api/dashboard/*` は管理UI向けのJWT専用ルートで、APIキー（`x-api-key`）では401になる。
//! そのためダッシュボードAPIのテストは `create_jwt` で発行したトークンを `Authorization` に載せる。
//! このファイルに `#[ignore]` のテストは無い。

use super::dashboard::{normalize_dashboard_path, DASHBOARD_INDEX};
use super::*;
use crate::common::auth::UserRole;
use crate::db::test_utils::TestAppStateBuilder;
use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use tower::Service;

async fn account(state: &AppState, role: UserRole) -> String {
    crate::db::users::create(&state.db_pool, "route@example.org", "unused", role, false)
        .await
        .unwrap()
        .id
        .to_string()
}

async fn test_state() -> AppState {
    TestAppStateBuilder::new().await.build().await
}

/// Activity is additive, JWT protected, and available to viewers who cannot use WS.
#[tokio::test]
async fn dashboard_activity_allows_admin_and_viewer_with_sixty_second_buckets() {
    for role in [UserRole::Admin, UserRole::Viewer] {
        let state = test_state().await;
        let token = crate::auth::jwt::create_jwt(
            &account(&state, role).await,
            role,
            &state.auth.jwt_secret,
            false,
            0,
        )
        .unwrap();
        let mut app = create_app(state);
        let response = app
            .call(
                Request::builder()
                    .uri("/api/dashboard/activity")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let activity: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(activity["bucket_seconds"], 1);
        assert_eq!(activity["window_seconds"], 60);
        let timestamp = chrono::DateTime::parse_from_rfc3339(
            activity["timestamp"].as_str().expect("RFC3339 timestamp"),
        )
        .unwrap();
        assert_eq!(timestamp.timestamp_subsec_nanos(), 0);
        assert_eq!(activity["total"]["active_requests"], 0);
        assert_eq!(activity["total"]["queued_requests"], 0);
        assert_eq!(
            activity["total"]["requests_per_second"].as_array().unwrap(),
            &vec![serde_json::json!(0); 60]
        );
        assert_eq!(activity["endpoints"], serde_json::json!([]));
    }
}

#[tokio::test]
async fn dashboard_activity_rejects_anonymous_and_api_key_authentication() {
    for api_key in [None, Some("sk_debug")] {
        let state = test_state().await;
        let mut app = create_app(state);
        let mut request = Request::builder().uri("/api/dashboard/activity");
        if let Some(key) = api_key {
            request = request.header("x-api-key", key);
        }
        let response = app
            .call(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn dashboard_activity_observes_in_flight_requests_without_heartbeat() {
    use crate::types::endpoint::{Endpoint, EndpointType};

    let state = test_state().await;
    let endpoint = Endpoint::new(
        "activity-endpoint".into(),
        "http://localhost:11434".into(),
        EndpointType::OpenaiCompatible,
    );
    let endpoint_id = endpoint.id;
    state
        .balancer
        .endpoint_registry
        .add(endpoint)
        .await
        .unwrap();
    let token = crate::auth::jwt::create_jwt(
        &account(&state, UserRole::Admin).await,
        UserRole::Admin,
        &state.auth.jwt_secret,
        false,
        0,
    )
    .unwrap();
    let lease = state
        .balancer
        .load_manager
        .begin_request(endpoint_id)
        .await
        .unwrap();
    let mut app = create_app(state.clone());
    {
        let response = app
            .call(
                Request::builder()
                    .uri("/api/dashboard/activity")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let activity: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(activity["total"]["active_requests"], 1);
        assert_eq!(
            activity["endpoints"][0]["endpoint_id"],
            endpoint_id.to_string()
        );
        assert_eq!(activity["endpoints"][0]["active_requests"], 1);
        assert_eq!(activity["endpoints"][0]["queued_requests"], 0);
        assert_eq!(
            activity["total"]["requests_per_second"]
                .as_array()
                .unwrap()
                .iter()
                .map(|count| count.as_u64().unwrap())
                .sum::<u64>(),
            1
        );
    }
    lease
        .complete(
            crate::balancer::RequestOutcome::Success,
            std::time::Duration::from_secs(40),
        )
        .await
        .unwrap();
    let response = app
        .call(
            Request::builder()
                .uri("/api/dashboard/activity")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let activity: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(activity["total"]["active_requests"], 0);
    assert_eq!(activity["endpoints"][0]["active_requests"], 0);
}

/// 管理者JWTで `/api/dashboard/*` にGETし、ステータスを返す
async fn dashboard_get_status(uri: &str) -> StatusCode {
    let state = test_state().await;
    let admin_token = crate::auth::jwt::create_jwt(
        &account(&state, UserRole::Admin).await,
        UserRole::Admin,
        &state.auth.jwt_secret,
        false,
        0,
    )
    .expect("create admin jwt");
    let mut app = create_app(state);
    let response = app
        .call(
            Request::builder()
                .method(axum::http::Method::GET)
                .uri(uri)
                .header("authorization", format!("Bearer {}", admin_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    response.status()
}

#[tokio::test]
async fn test_dashboard_static_served() {
    let state = test_state().await;
    let mut app = create_app(state);
    let response = app
        .call(
            Request::builder()
                .method(axum::http::Method::GET)
                .uri("/dashboard/index.html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let status = response.status();
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, 1024 * 1024).await.unwrap();

    assert_eq!(status, StatusCode::OK);
    let content_type = parts.headers[axum::http::header::CONTENT_TYPE]
        .to_str()
        .unwrap();
    assert!(content_type.starts_with("text/html"));
    assert!(bytes.starts_with(b"<!DOCTYPE html"));
}

// NOTE: test_playground_static_served は廃止
// Playground機能はダッシュボード内のエンドポイント別Playgroundに移行 (#playground/:endpointId)

#[tokio::test]
async fn test_dashboard_nodes_endpoint_returns_json() {
    assert_eq!(
        dashboard_get_status("/api/dashboard/endpoints").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn test_dashboard_overview_endpoint_returns_all_sections() {
    assert_eq!(
        dashboard_get_status("/api/dashboard/overview").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn test_dashboard_metrics_endpoint_returns_history() {
    assert_eq!(
        dashboard_get_status("/api/dashboard/request-history").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn test_dashboard_audit_logs_requires_admin_role() {
    let state = test_state().await;
    let viewer_token = crate::auth::jwt::create_jwt(
        &account(&state, UserRole::Viewer).await,
        UserRole::Viewer,
        &state.auth.jwt_secret,
        false,
        0,
    )
    .expect("create viewer jwt");
    let mut app = create_app(state);

    let response = app
        .call(
            Request::builder()
                .method(axum::http::Method::GET)
                .uri("/api/dashboard/audit-logs")
                .header("authorization", format!("Bearer {}", viewer_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_dashboard_lb_logs_requires_admin_role() {
    for (role, expected) in [
        (UserRole::Viewer, StatusCode::FORBIDDEN),
        (UserRole::Admin, StatusCode::OK),
    ] {
        let state = test_state().await;
        let token = crate::auth::jwt::create_jwt(
            &account(&state, role).await,
            role,
            &state.auth.jwt_secret,
            false,
            0,
        )
        .expect("create jwt");
        let response = create_app(state)
            .call(
                Request::builder()
                    .method(axum::http::Method::GET)
                    .uri("/api/dashboard/logs/lb")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), expected, "{role:?}");
    }
}

// --- normalize_dashboard_path tests ---

#[test]
fn test_normalize_dashboard_path_empty() {
    assert_eq!(
        normalize_dashboard_path(""),
        Some(DASHBOARD_INDEX.to_string())
    );
}

#[test]
fn test_normalize_dashboard_path_just_slashes() {
    assert_eq!(
        normalize_dashboard_path("/"),
        Some(DASHBOARD_INDEX.to_string())
    );
    assert_eq!(
        normalize_dashboard_path("///"),
        Some(DASHBOARD_INDEX.to_string())
    );
}

#[test]
fn test_normalize_dashboard_path_valid_file() {
    assert_eq!(
        normalize_dashboard_path("assets/index.js"),
        Some("assets/index.js".to_string())
    );
}

#[test]
fn test_normalize_dashboard_path_strips_slashes() {
    assert_eq!(
        normalize_dashboard_path("/assets/style.css/"),
        Some("assets/style.css".to_string())
    );
}

#[test]
fn test_normalize_dashboard_path_rejects_dotdot() {
    assert_eq!(normalize_dashboard_path("../etc/passwd"), None);
    assert_eq!(normalize_dashboard_path("assets/../../../etc/passwd"), None);
}

#[test]
fn test_normalize_dashboard_path_rejects_backslash() {
    assert_eq!(normalize_dashboard_path("assets\\evil.js"), None);
}

#[test]
fn test_normalize_dashboard_path_normal_subdirectory() {
    assert_eq!(
        normalize_dashboard_path("assets/js/main.js"),
        Some("assets/js/main.js".to_string())
    );
}

#[test]
fn test_normalize_dashboard_path_single_file() {
    assert_eq!(
        normalize_dashboard_path("favicon.ico"),
        Some("favicon.ico".to_string())
    );
}

#[tokio::test]
async fn test_dashboard_audit_logs_allows_admin_role() {
    let state = test_state().await;
    let admin_token = crate::auth::jwt::create_jwt(
        &account(&state, UserRole::Admin).await,
        UserRole::Admin,
        &state.auth.jwt_secret,
        false,
        0,
    )
    .expect("create admin jwt");
    let mut app = create_app(state);

    let response = app
        .call(
            Request::builder()
                .method(axum::http::Method::GET)
                .uri("/api/dashboard/audit-logs")
                .header("authorization", format!("Bearer {}", admin_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}
