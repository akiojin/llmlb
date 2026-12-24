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
    manager: llmlb::update::UpdateManager,
    _data: tempfile::TempDir,
}

impl Lb {
    async fn new() -> Self {
        let github = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/akiojin/llmlb/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
            .mount(&github)
            .await;
        let data = tempfile::tempdir().unwrap();
        let pool = create_test_db_pool().await;
        let mut state = crate::support::lb::create_test_state(pool.clone()).await;
        state.lifecycle.update_manager =
            llmlb::update::UpdateManager::new_with_data_dir_and_config(
                reqwest::Client::new(),
                state.lifecycle.inference_gate.clone(),
                state.lifecycle.shutdown.clone(),
                data.path(),
                Some(github.uri()),
            )
            .unwrap();
        let manager = state.lifecycle.update_manager.clone();
        Self {
            app: llmlb::api::create_app(state),
            pool,
            github,
            manager,
            _data: data,
        }
    }

    /// GitHub の一覧を、この版だけにする。配布物の取得は失敗する
    async fn publish(&self, version: &str) {
        let assets: Vec<_> = [
            "linux-x86_64.tar.gz",
            "linux-arm64.tar.gz",
            "macos-x86_64.tar.gz",
            "macos-arm64.tar.gz",
            "windows-x86_64.zip",
        ]
        .map(|name| {
            json!({
                "name": format!("llmlb-{name}"),
                "browser_download_url": format!("{}/download/{version}/{name}", self.github.uri()),
            })
        })
        .to_vec();
        self.github.reset().await;
        Mock::given(method("GET"))
            .and(path("/repos/akiojin/llmlb/releases"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
                "tag_name": format!("v{version}"),
                "html_url": "https://example.com/release",
                "prerelease": true,
                "assets": assets,
            }])))
            .mount(&self.github)
            .await;
    }

    /// 全体管理者で RC 版を候補にし、`99.0.0-rc.1` が見つかった状態にする
    async fn with_candidate() -> (Self, String) {
        let lb = Self::new().await;
        lb.publish("99.0.0-rc.1").await;
        let (_, admin) = lb.token(UserRole::Admin).await;
        let change = json!({"channel": "release_candidates"});
        let (status, body) = lb.call("PUT", URI, &admin, change).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["update"]["latest"], "99.0.0-rc.1", "{body}");
        (lb, admin)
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

/// RC版は、版を示して承認しない限り、どの経路からも適用も予約もできない
#[tokio::test]
async fn a_candidate_is_applied_only_if_the_approval_names_it() {
    let (lb, admin) = Lb::with_candidate().await;
    let apply = "/api/system/update/apply";
    let schedule = "/api/system/update/schedule";
    for (uri, body) in [
        (apply, json!({})),
        (apply, json!({"version": "99.0.0-rc.2"})),
        ("/api/system/update/apply/force", json!({})),
        (schedule, json!({"mode": "idle"})),
        (schedule, json!({"mode": "idle", "version": "98.0.0"})),
    ] {
        let (status, answer) = lb.call("POST", uri, &admin, body.clone()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri} {body} {answer}");
        assert!(
            answer.to_string().contains("99.0.0-rc.1"),
            "{uri} {body} {answer}"
        );
    }
    let (_, body) = lb.call("GET", schedule, &admin, Value::Null).await;
    assert!(body["schedule"].is_null(), "{body}");

    let named = json!({"mode": "idle", "version": "99.0.0-rc.1"});
    let (status, body) = lb.call("POST", schedule, &admin, named.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["schedule"]["target_version"], "99.0.0-rc.1");
    let (status, body) = lb.call("POST", apply, &admin, named).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
}

/// 適用の直前の確認で別の版が見つかったら、前の承認では適用しない
#[tokio::test]
async fn a_version_found_after_the_approval_needs_another_one() {
    let (lb, admin) = Lb::with_candidate().await;
    let events = llmlb::events::create_shared_event_bus();
    let mut changes = events.subscribe();
    lb.manager.set_event_bus(events);
    lb.manager.start_background_tasks();
    lb.publish("99.0.0-rc.2").await;
    let (status, body) = lb
        .call(
            "POST",
            "/api/system/update/apply",
            &admin,
            json!({"version": "99.0.0-rc.1"}),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");

    let refused = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            let _ = changes.recv().await;
            let history = lb.manager.get_history();
            if let [entry] = history.as_slice() {
                break entry.clone();
            }
        }
    })
    .await
    .expect("the apply must stop and say why");
    assert_eq!(refused.version, "99.0.0-rc.1");
    let message = refused.message.unwrap();
    assert!(message.contains("99.0.0-rc.2"), "{message}");
    assert!(message.contains("approve"), "{message}");
    // 新しい版はまだ試していないため、失敗ではなく候補として示す
    let (_, body) = lb.call("GET", "/api/system", &admin, Value::Null).await;
    assert_eq!(body["update"]["state"], "available", "{body}");
    assert_eq!(body["update"]["latest"], "99.0.0-rc.2");
    let requests = lb.github.received_requests().await.unwrap();
    assert!(
        !requests
            .iter()
            .any(|r| r.url.path().starts_with("/download/99.0.0-rc.2/")),
        "an unapproved version must not be downloaded for the apply"
    );
}
