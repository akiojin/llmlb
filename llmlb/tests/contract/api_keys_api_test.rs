//! APIキー管理API Contract Tests
//!
//! GET /api/me/api-keys, POST /api/me/api-keys,
//! PUT /api/me/api-keys/{id}, DELETE /api/me/api-keys/{id}

use crate::support::api_keys::request_for;
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use llmlb::common::auth::UserRole;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn login_as(app: &Router, username: &str, password: &str) -> String {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "username": username,
                        "password": password
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let data: Value = serde_json::from_slice(&body).unwrap();
    data["token"].as_str().unwrap().to_string()
}

/// 未認証と不正なトークンでは、どの操作も 401 になる（US-013）。
#[tokio::test]
async fn api_key_routes_require_authentication() {
    let (app, pool) = crate::support::lb::create_test_lb_default_auth().await;
    let one = format!("/api/me/api-keys/{}", uuid::Uuid::new_v4());
    for (method, uri) in [
        ("GET", "/api/me/api-keys"),
        ("POST", "/api/me/api-keys"),
        ("PUT", one.as_str()),
        ("DELETE", one.as_str()),
    ] {
        for token in [None, Some("invalid"), Some("sk_debug")] {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json");
            if let Some(token) = token {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::from("{}")).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{method}");
        }
    }
    let keys: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM api_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(keys, 0);
}

/// 同じ発行者の有効なキーと同名の発行・改名は 400。失効したキーの名前は再び使える。
#[tokio::test]
async fn api_key_names_are_unique_among_usable_keys() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let hash = llmlb::auth::password::hash_password("password123").unwrap();
    llmlb::db::users::create(&pool, "admin", &hash, UserRole::Admin, false)
        .await
        .unwrap();
    let jwt = login_as(&app, "admin", "password123").await;
    let send = |method: &'static str, uri: String, body: Value| {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {jwt}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let app = app.clone();
        async move {
            let response = app.oneshot(request).await.unwrap();
            let status = response.status();
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&body).unwrap_or_default(),
            )
        }
    };
    let keys = "/api/me/api-keys".to_string();
    let first = request_for(&pool, "admin", "first").await;
    let second = request_for(&pool, "admin", "second").await;
    let (status, issued) = send("POST", keys.clone(), first.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    let first_uri = format!("{keys}/{}", issued["id"].as_str().unwrap());
    let (status, issued) = send("POST", keys.clone(), second).await;
    assert_eq!(status, StatusCode::CREATED);
    let second_uri = format!("{keys}/{}", issued["id"].as_str().unwrap());

    let (status, body) = send("POST", keys.clone(), first.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("already exists"));
    let rename = json!({"name": "first"});
    let (status, _) = send("PUT", second_uri.clone(), rename.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send("PUT", first_uri.clone(), rename.clone()).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send("DELETE", first_uri, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send("PUT", second_uri, rename).await;
    assert_eq!(status, StatusCode::OK);
}
