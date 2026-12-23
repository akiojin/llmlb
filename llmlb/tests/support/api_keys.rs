//! Issue #1031: accounts, organizations and keys shared by the API key tests.

use super::lb::{build_test_router, test_jwt_secret, with_connect_info};
use axum::{
    body::{to_bytes, Body},
    http::{header, HeaderMap, Request},
    Router,
};
use chrono::{DateTime, Utc};
use llmlb::{
    auth::jwt::create_jwt,
    common::auth::{ApiKeyPermission, UserRole},
    db::users,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};
use tower::ServiceExt;
use uuid::Uuid;

pub const KEYS: &str = "/api/me/api-keys";

/// A key as it existed before attribution: no kind, user or organization.
#[allow(dead_code)]
pub struct Unattributed {
    pub id: Uuid,
    pub key: String,
}

#[allow(dead_code)]
pub async fn unattributed(
    pool: &SqlitePool,
    name: &str,
    creator: Uuid,
    expires_at: Option<DateTime<Utc>>,
    permissions: Vec<ApiKeyPermission>,
) -> Result<Unattributed, sqlx::Error> {
    let id = Uuid::new_v4();
    let key = format!("sk_{}", id.simple());
    let hash: String = Sha256::digest(key.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    sqlx::query(
        "INSERT INTO api_keys(id,key_hash,key_prefix,name,created_by,created_at,expires_at,permissions)
         VALUES(?,?,?,?,?,?,?,?)",
    )
    .bind(id.to_string())
    .bind(hash)
    .bind(&key[..10])
    .bind(name)
    .bind(creator.to_string())
    .bind(Utc::now().to_rfc3339())
    .bind(expires_at.map(|at| at.to_rfc3339()))
    .bind(serde_json::to_string(&permissions).unwrap())
    .execute(pool)
    .await?;
    Ok(Unattributed { id, key })
}

/// Read work that a request leaves running until it is `ready`, or the last state.
#[allow(dead_code)]
pub async fn eventually<T, F: std::future::Future<Output = T>>(
    read: impl Fn() -> F,
    ready: impl Fn(&T) -> bool,
) -> T {
    let mut state = read().await;
    for _ in 0..200 {
        if ready(&state) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        state = read().await;
    }
    state
}

/// A valid issue request for a key that `username` uses in the organization "Fixture".
#[allow(dead_code)]
pub async fn request_for(pool: &SqlitePool, username: &str, name: &str) -> Value {
    let organization = Uuid::from_u128(1);
    let user = users::find_by_username(pool, username)
        .await
        .unwrap()
        .unwrap();
    sqlx::query("INSERT OR IGNORE INTO organizations VALUES(?,'Fixture','fixture','active')")
        .bind(organization.to_string())
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT OR IGNORE INTO organization_memberships VALUES(?,?,'member')")
        .bind(organization.to_string())
        .bind(user.id.to_string())
        .execute(pool)
        .await
        .unwrap();
    json!({
        "name": name,
        "kind": "personal",
        "user_id": user.id,
        "organization_id": organization,
        "permissions": ["openai.inference", "openai.models.read"],
        "expires_in_days": 90,
    })
}

#[allow(dead_code)]
#[derive(Clone)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub jwt: String,
}

/// X issues keys and Y uses them. Y belongs to A and B. `manager` administers A
/// and is only a member of B. `owner` administers both so that A and B stay managed.
#[allow(dead_code)]
pub struct World {
    pub app: Router,
    pub pool: SqlitePool,
    pub x: Account,
    pub root: Account,
    pub y: Account,
    pub manager: Account,
    pub owner: Account,
    pub outsider: Account,
    pub a: String,
    pub b: String,
    _dir: tempfile::TempDir,
}

#[allow(dead_code)]
pub struct Issued {
    pub id: String,
    pub key: String,
    pub body: Value,
}

#[allow(dead_code)]
impl World {
    pub async fn new() -> Self {
        // A file database lets a second connection observe committed state.
        let dir = tempfile::tempdir().unwrap();
        let pool = SqlitePool::connect_with(
            SqliteConnectOptions::new()
                .filename(dir.path().join("keys.db"))
                .create_if_missing(true),
        )
        .await
        .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let app = build_test_router(pool.clone()).await;
        let x = account(&pool, "x@example.org", UserRole::Admin).await;
        let root = account(&pool, "root@example.org", UserRole::Admin).await;
        let y = account(&pool, "y@example.org", UserRole::Viewer).await;
        let manager = account(&pool, "manager@example.org", UserRole::Viewer).await;
        let owner = account(&pool, "owner@example.org", UserRole::Viewer).await;
        let outsider = account(&pool, "outsider@example.org", UserRole::Viewer).await;
        let (a, b) = (Uuid::new_v4().to_string(), Uuid::new_v4().to_string());
        for (id, name) in [(&a, "East"), (&b, "West")] {
            sqlx::query("INSERT INTO organizations VALUES(?,?,?,'active')")
                .bind(id)
                .bind(name)
                .bind(name.to_lowercase())
                .execute(&pool)
                .await
                .unwrap();
        }
        let world = Self {
            app,
            pool,
            x,
            root,
            y,
            manager,
            owner,
            outsider,
            a,
            b,
            _dir: dir,
        };
        for (organization, user, role) in [
            (&world.a, &world.y, "member"),
            (&world.b, &world.y, "member"),
            (&world.a, &world.manager, "admin"),
            (&world.b, &world.manager, "member"),
            (&world.a, &world.owner, "admin"),
            (&world.b, &world.owner, "admin"),
        ] {
            world.join(organization, user, role).await;
        }
        world
    }

    pub async fn join(&self, organization: &str, user: &Account, role: &str) {
        sqlx::query("INSERT INTO organization_memberships VALUES(?,?,?)")
            .bind(organization)
            .bind(&user.id)
            .bind(role)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    pub async fn send(
        &self,
        token: &str,
        method: &str,
        path: &str,
        input: Value,
    ) -> (u16, HeaderMap, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if !token.is_empty() {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = self
            .app
            .clone()
            .oneshot(with_connect_info(
                request.body(Body::from(input.to_string())).unwrap(),
            ))
            .await
            .unwrap();
        let (status, headers) = (response.status().as_u16(), response.headers().clone());
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            headers,
            serde_json::from_slice(&body).unwrap_or(Value::Null),
        )
    }

    pub async fn call(&self, token: &str, method: &str, path: &str, input: Value) -> (u16, Value) {
        let (status, _, body) = self.send(token, method, path, input).await;
        (status, body)
    }

    /// The request body X sends to issue a key that Y uses.
    pub fn request(&self, kind: &str, organization: &str) -> Value {
        json!({
            "name": format!("key-{}", Uuid::new_v4()),
            "kind": kind,
            "user_id": self.y.id,
            "organization_id": organization,
            "permissions": ["openai.inference", "endpoints.read"],
            "expires_in_days": 90,
        })
    }

    pub async fn issue(&self, kind: &str, organization: &str) -> Issued {
        self.issue_with(self.request(kind, organization)).await
    }

    pub async fn issue_with(&self, request: Value) -> Issued {
        let (status, body) = self.call(&self.x.jwt, "POST", KEYS, request).await;
        assert_eq!(status, 201, "issue: {}", body["error"]);
        Issued {
            id: body["id"].as_str().unwrap().into(),
            key: body["key"].as_str().unwrap().into(),
            body,
        }
    }

    /// Whether the very next inference request passes authorization. The model
    /// does not exist, so an authorized request ends in 404 or 503.
    pub async fn infers(&self, key: &str) -> bool {
        let (status, _) = self.inference(key).await;
        assert!(matches!(status, 401 | 403 | 404 | 503), "status {status}");
        !matches!(status, 401 | 403)
    }

    pub async fn inference(&self, key: &str) -> (u16, Value) {
        self.call(
            key,
            "POST",
            "/v1/chat/completions",
            json!({"model":"absent","messages":[{"role":"user","content":"hi"}]}),
        )
        .await
    }

    /// Whether the next management request made with the key is authorized.
    pub async fn manages(&self, key: &str) -> bool {
        let (status, _) = self.call(key, "GET", "/api/endpoints", Value::Null).await;
        assert!(matches!(status, 200 | 401 | 403), "status {status}");
        status == 200
    }

    pub async fn state(&self, id: &str) -> String {
        let (status, body) = self.call(&self.root.jwt, "GET", KEYS, Value::Null).await;
        assert_eq!(status, 200);
        body["api_keys"]
            .as_array()
            .unwrap()
            .iter()
            .find(|key| key["id"] == id)
            .expect("revoked keys stay listed")["state"]
            .as_str()
            .unwrap()
            .into()
    }

    pub async fn inject(&self, trigger: &str) {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER inject {trigger}"
        )))
        .execute(&self.pool)
        .await
        .unwrap();
    }

    pub async fn clear_injection(&self) {
        sqlx::query("DROP TRIGGER inject")
            .execute(&self.pool)
            .await
            .unwrap();
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }
}

#[allow(dead_code)]
pub async fn account(pool: &SqlitePool, name: &str, role: UserRole) -> Account {
    let user = users::create(pool, name, "unused", role, false)
        .await
        .unwrap();
    let id = user.id.to_string();
    let jwt = create_jwt(&id, role, &test_jwt_secret(), false, 0).unwrap();
    Account {
        id,
        name: name.into(),
        jwt,
    }
}
