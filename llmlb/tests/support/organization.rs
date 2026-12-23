use axum::{
    body::{to_bytes, Body},
    http::{header, Request},
    Router,
};
use llmlb::{auth::jwt::create_jwt, common::auth::UserRole, db::users};
use serde_json::Value;
use sqlx::SqlitePool;
use tower::ServiceExt;

pub const PATH: &str = "/api/organizations";

pub async fn identity(pool: &SqlitePool, username: &str, role: UserRole) -> (String, String) {
    let user = users::create(pool, username, "unused", role, false)
        .await
        .unwrap();
    let id = user.id.to_string();
    let jwt = create_jwt(&id, role, &crate::support::lb::test_jwt_secret(), false, 0).unwrap();
    (id, jwt)
}

pub async fn call(
    app: &Router,
    token: &str,
    method: &str,
    path: &str,
    input: Value,
) -> (u16, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    if path == "/v1/messages" {
        req = req
            .header("anthropic-version", "2023-06-01")
            .header("x-api-key", token);
    } else if !token.is_empty() {
        req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(req.body(Body::from(input.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    if method == "POST" && path == PATH && status == 201 {
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

pub async fn counts(pool: &SqlitePool) -> (i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM organizations),
                (SELECT count(*) FROM organization_memberships),
                (SELECT count(*) FROM users),
                (SELECT count(*) FROM organization_events)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}
