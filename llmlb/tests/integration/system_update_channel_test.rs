//! 更新チャンネルの API（Issue #1044）

use crate::support::lb::{create_test_db_pool, test_jwt_secret};
use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use llmlb::common::auth::UserRole;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const URI: &str = "/api/system/update/channel";

struct Lb {
    app: Router,
    pool: SqlitePool,
    github: MockServer,
    _data: tempfile::TempDir,
}

impl Lb {
    async fn new() -> Self {
        let github = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/o/r/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
            .mount(&github)
            .await;
        let data = tempfile::tempdir().unwrap();
        std::env::set_var("LLMLB_DATA_DIR", data.path());
        let pool = create_test_db_pool().await;
        let mut state = crate::support::lb::create_test_state(pool.clone()).await;
        state.lifecycle.update_manager = llmlb::update::UpdateManager::new_with_config(
            reqwest::Client::new(),
            state.lifecycle.inference_gate.clone(),
            state.lifecycle.shutdown.clone(),
            "o".into(),
            "r".into(),
            Some(github.uri()),
        )
        .unwrap();
        Self {
            app: llmlb::api::create_app(state),
            pool,
            github,
            _data: data,
        }
    }

    async fn token(&self, role: UserRole) -> (Uuid, String) {
        let id = Uuid::new_v4();
        llmlb::db::users::create_with_id(&self.pool, id, &id.to_string(), "unused", role, false)
            .await
            .unwrap();
        let token =
            llmlb::auth::jwt::create_jwt(&id.to_string(), role, &test_jwt_secret(), false, 0)
                .unwrap();
        (id, token)
    }

    async fn call(&self, method: &str, uri: &str, token: &str, body: Value) -> (StatusCode, Value) {
        let response = self
            .app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

#[tokio::test]
#[serial_test::serial]
async fn a_global_administrator_switches_the_channel() {
    let lb = Lb::new().await;
    let (_, admin) = lb.token(UserRole::Admin).await;
    let (status, body) = lb.call("GET", URI, &admin, Value::Null).await;
    assert_eq!(
        (status, &body["channel"]),
        (StatusCode::OK, &json!("stable"))
    );

    let (status, body) = lb
        .call("PUT", URI, &admin, json!({"channel": "release_candidates"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["channel"], "release_candidates");
    // 応答の時点で、新しいチャンネルの確認が済んでいる
    assert_eq!(body["update"]["state"], "up_to_date");
    assert!(body["update"]["checked_at"].is_string());
    assert_eq!(lb.github.received_requests().await.unwrap().len(), 1);

    let (_, body) = lb.call("GET", URI, &admin, Value::Null).await;
    assert_eq!(body["channel"], "release_candidates");
    let (status, _) = lb
        .call("PUT", URI, &admin, json!({"channel": "nightly"}))
        .await;
    assert!(status.is_client_error(), "{status}");
}

#[tokio::test]
#[serial_test::serial]
async fn everyone_else_is_refused() {
    let lb = Lb::new().await;
    let (viewer_id, viewer) = lb.token(UserRole::Viewer).await;
    // 組織管理者も、全体に効く設定は変えられない
    sqlx::query("INSERT INTO organizations VALUES('org','Org','org','active')")
        .execute(&lb.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO organization_memberships VALUES('org',?,'admin')")
        .bind(viewer_id.to_string())
        .execute(&lb.pool)
        .await
        .unwrap();
    let change = json!({"channel": "release_candidates"});
    for (method, body) in [("GET", Value::Null), ("PUT", change.clone())] {
        let (status, _) = lb.call(method, URI, &viewer, body.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method}");
        let (status, _) = lb.call(method, URI, "sk_debug", body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} API key");
    }

    // 汎用の設定APIからは、全体管理者でも扱えない
    let (_, admin) = lb.token(UserRole::Admin).await;
    let generic = "/api/dashboard/settings/update_channel";
    let (status, _) = lb.call("GET", generic, &admin, Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = lb
        .call(
            "PUT",
            generic,
            &admin,
            json!({"value": "release_candidates"}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, body) = lb.call("GET", URI, &admin, Value::Null).await;
    assert_eq!(body["channel"], "stable");
}
