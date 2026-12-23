//! Issue #1031, work order unit 7: every state change is judged by the first
//! request after the commit was observed on another connection.

use crate::support::api_keys::{unattributed, Issued, World, KEYS};
use llmlb::common::auth::ApiKeyPermission;
use serde_json::{json, Value};

struct Keys {
    a: [Issued; 2],
    b: [Issued; 2],
}

/// Personal and shared keys of A and B, all of them already used.
async fn keys(w: &World) -> Keys {
    let keys = Keys {
        a: [
            w.issue("personal", &w.a).await,
            w.issue("shared", &w.a).await,
        ],
        b: [
            w.issue("personal", &w.b).await,
            w.issue("shared", &w.b).await,
        ],
    };
    for key in keys.a.iter().chain(&keys.b) {
        assert!(w.infers(&key.key).await && w.manages(&key.key).await);
    }
    keys
}

async fn root(w: &World, method: &str, path: &str, input: Value) {
    let (status, body) = w.call(&w.root.jwt, method, path, input).await;
    assert!(
        (200..300).contains(&status),
        "{method} {path}: {status} {body}"
    );
}

/// [personal, shared] inference and [personal, shared] management.
async fn verdict(w: &World, keys: &[Issued; 2]) -> ([bool; 2], [bool; 2]) {
    (
        [w.infers(&keys[0].key).await, w.infers(&keys[1].key).await],
        [w.manages(&keys[0].key).await, w.manages(&keys[1].key).await],
    )
}

const ALL: ([bool; 2], [bool; 2]) = ([true; 2], [true; 2]);
const NONE: ([bool; 2], [bool; 2]) = ([false; 2], [false; 2]);

/// ②⑤, TEN-001 FR-015 to FR-018: the work order's judgement table.
#[tokio::test]
async fn state_changes_follow_the_judgement_table() {
    for change in [
        "demote x",
        "disable x",
        "delete x",
        "disable y",
        "delete y",
        "remove y",
        "archive a",
        "stop shared",
    ] {
        let w = World::new().await;
        let k = keys(&w).await;
        let user = |id: &str| format!("/api/users/{id}");
        let disable = |id: &str| format!("/api/users/{id}/disable");
        let member = |org: &str| format!("/api/organizations/{org}/members/{}", w.y.id);
        match change {
            "demote x" => root(&w, "PUT", &user(&w.x.id), json!({"role":"viewer"})).await,
            "disable x" => root(&w, "POST", &disable(&w.x.id), Value::Null).await,
            "delete x" => root(&w, "DELETE", &user(&w.x.id), Value::Null).await,
            "disable y" => root(&w, "POST", &disable(&w.y.id), Value::Null).await,
            "delete y" => {
                root(&w, "DELETE", &member(&w.a), Value::Null).await;
                root(&w, "DELETE", &member(&w.b), Value::Null).await;
                root(&w, "DELETE", &user(&w.y.id), Value::Null).await;
            }
            "remove y" => root(&w, "DELETE", &member(&w.a), Value::Null).await,
            "archive a" => {
                let path = format!("/api/organizations/{}/archive", w.a);
                root(&w, "POST", &path, json!({"name":"East"})).await;
            }
            _ => {
                let path = format!("/api/organizations/{}/api-keys/{}/stop", w.a, k.a[1].id);
                assert_eq!(
                    w.call(&w.manager.jwt, "POST", &path, Value::Null).await.0,
                    204
                );
            }
        }
        let (a, b) = match change {
            "demote x" => (([true; 2], [false; 2]), ([true; 2], [false; 2])),
            "disable x" | "delete x" => (([false, true], [false; 2]), ([false, true], [false; 2])),
            "disable y" | "delete y" => (NONE, NONE),
            "remove y" | "archive a" => (NONE, ALL),
            _ => (([true, false], [true, false]), ALL),
        };
        assert_eq!(verdict(&w, &k.a).await, a, "{change}: A");
        assert_eq!(verdict(&w, &k.b).await, b, "{change}: B");
        // Rows and the issuer's ID survive every change.
        let kept: i64 =
            sqlx::query_scalar("SELECT count(*) FROM api_keys WHERE created_by=? AND user_id=?")
                .bind(&w.x.id)
                .bind(&w.y.id)
                .fetch_one(&w.pool)
                .await
                .unwrap();
        assert_eq!(kept, 4, "{change}");
    }
}

/// ②, AC-023: management needs the permission given at issue and the issuer's
/// current delegation, for attributed and for older keys.
#[tokio::test]
async fn management_needs_permission_and_current_delegation() {
    for delegated in [true, false] {
        let w = World::new().await;
        let mut request = w.request("shared", &w.a);
        request["permissions"] = json!(["openai.inference"]);
        let without = w.issue_with(request).await;
        let with = w.issue("shared", &w.a).await;
        let old = unattributed(
            &w.pool,
            "before",
            w.x.id.parse().unwrap(),
            None,
            vec![ApiKeyPermission::EndpointsRead],
        )
        .await
        .unwrap();
        if !delegated {
            let path = format!("/api/users/{}", w.x.id);
            root(&w, "PUT", &path, json!({"role":"viewer"})).await;
        }
        assert_eq!(w.manages(&with.key).await, delegated);
        assert_eq!(w.manages(&old.key).await, delegated);
        assert!(!w.manages(&without.key).await);
        assert!(w.infers(&with.key).await && w.infers(&without.key).await);
    }
}

/// ⑤: a disabled account loses its session, sign-in and keys at once, also when
/// it issued them itself and when the issuer was disabled before.
#[tokio::test]
async fn disabled_account_is_refused_everywhere() {
    let w = World::new().await;
    let mut own = w.request("personal", &w.a);
    own["user_id"] = json!(w.x.id);
    w.join(&w.a, &w.x, "member").await;
    let own = w.issue_with(own).await;
    let hash = llmlb::auth::password::hash_password("Password-1234").unwrap();
    sqlx::query("UPDATE users SET password_hash=?")
        .bind(hash)
        .execute(&w.pool)
        .await
        .unwrap();
    let login = |name: &str| json!({"username":name,"password":"Password-1234"});
    for account in [&w.x, &w.y] {
        assert_eq!(
            w.call("", "POST", "/api/auth/login", login(&account.name))
                .await
                .0,
            200
        );
    }
    let k = keys(&w).await;
    let disable = |id: &str| format!("/api/users/{id}/disable");
    for account in [&w.manager, &w.owner, &w.y] {
        let (status, _) = w
            .call(&account.jwt, "POST", &disable(&w.y.id), Value::Null)
            .await;
        assert_eq!(status, 403);
    }
    root(&w, "POST", &disable(&w.x.id), Value::Null).await;
    assert!(!w.infers(&own.key).await);
    assert_eq!(verdict(&w, &k.a).await.0, [false, true]);
    root(&w, "POST", &disable(&w.y.id), Value::Null).await;
    assert_eq!(verdict(&w, &k.a).await, NONE);
    assert_eq!(verdict(&w, &k.b).await, NONE);
    for account in [&w.x, &w.y] {
        let (status, _) = w
            .call(&account.jwt, "GET", "/api/me/organizations", Value::Null)
            .await;
        assert_eq!(status, 401);
        let (status, _) = w
            .call("", "POST", "/api/auth/login", login(&account.name))
            .await;
        assert_eq!(status, 401);
    }
    assert_eq!(
        w.call(&w.root.jwt, "POST", &disable(&w.y.id), Value::Null)
            .await
            .0,
        409
    );
}

/// ⑤: a refused change stops nothing. The last administrators are protected
/// against disabling, deletion and demotion, counting only usable accounts.
#[tokio::test]
async fn refused_change_leaves_every_key_active() {
    let w = World::new().await;
    let disable = |id: &str| format!("/api/users/{id}/disable");
    let mut own = w.request("personal", &w.a);
    own["user_id"] = json!(w.root.id);
    w.join(&w.a, &w.root, "member").await;
    let own = w.issue_with(own).await;
    root(&w, "POST", &disable(&w.x.id), Value::Null).await;
    // `own` was issued by X as a personal key, so it stopped with X.
    assert!(!w.infers(&own.key).await);
    let (status, body) = w
        .call(
            &w.root.jwt,
            "POST",
            KEYS,
            json!({"name":"root","kind":"personal","user_id":w.root.id,"organization_id":w.a,
                   "permissions":["openai.inference","endpoints.read"],"expires_in_days":1}),
        )
        .await;
    assert_eq!(status, 201);
    let key = body["key"].as_str().unwrap();
    let user = format!("/api/users/{}", w.root.id);
    let member = format!("/api/organizations/{}/members/{}", w.a, w.root.id);
    let events = w.count("SELECT count(*) FROM management_events").await;
    for (method, path, input, expected) in [
        ("POST", disable(&w.root.id), Value::Null, 400),
        ("PUT", user.clone(), json!({"role":"viewer"}), 400),
        // The owner is the last administrator of B.
        ("POST", disable(&w.owner.id), Value::Null, 409),
    ] {
        assert_eq!(
            w.call(&w.root.jwt, method, &path, input).await.0,
            expected,
            "{method} {path}"
        );
    }
    assert!(w.infers(key).await && w.manages(key).await);
    assert_eq!(
        w.count("SELECT count(*) FROM management_events").await,
        events
    );
    root(&w, "DELETE", &member, Value::Null).await;
    let (status, _) = w.call(&w.root.jwt, "DELETE", &user, Value::Null).await;
    assert_eq!(
        status, 400,
        "existing answer for deleting the last administrator"
    );
    // An audit failure undoes the account change together with its key changes.
    let k = keys_by_root(&w).await;
    w.inject(
        "BEFORE INSERT ON management_events BEGIN SELECT RAISE(ABORT,'audit unavailable'); END",
    )
    .await;
    assert_eq!(
        w.call(&w.root.jwt, "POST", &disable(&w.y.id), Value::Null)
            .await
            .0,
        500
    );
    let member = format!("/api/organizations/{}/members/{}", w.a, w.y.id);
    assert_eq!(
        w.call(&w.root.jwt, "DELETE", &member, Value::Null).await.0,
        500
    );
    w.clear_injection().await;
    assert!(w.infers(&k).await && w.manages(&k).await);
}

async fn keys_by_root(w: &World) -> String {
    let (status, body) = w
        .call(&w.root.jwt, "POST", KEYS, w.request("shared", &w.a))
        .await;
    assert_eq!(status, 201);
    body["key"].as_str().unwrap().into()
}

/// ⑥: each condition alone is enough to refuse, and an unreadable state is
/// refused as unavailable instead of being guessed.
#[tokio::test]
async fn inference_needs_every_condition() {
    let break_one = [
        "UPDATE api_keys SET revoked_at='2026-01-01T00:00:00Z'",
        "UPDATE api_keys SET permissions='[\"endpoints.read\"]'",
        "UPDATE users SET disabled_at='2026-01-01T00:00:00Z' WHERE username='y@example.org'",
        "UPDATE users SET disabled_at='2026-01-01T00:00:00Z' WHERE username='x@example.org'",
        "UPDATE organizations SET state='archived' WHERE name='East'",
        "DELETE FROM organization_memberships WHERE role='member'",
    ];
    for sql in break_one {
        let w = World::new().await;
        let key = w.issue("personal", &w.a).await;
        assert!(w.infers(&key.key).await);
        sqlx::query(sql).execute(&w.pool).await.unwrap();
        assert!(!w.infers(&key.key).await, "{sql}");
    }
    for table in [
        "organization_memberships",
        "organizations",
        "users",
        "api_keys",
    ] {
        let w = World::new().await;
        let key = w.issue("personal", &w.a).await;
        assert!(w.infers(&key.key).await);
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "ALTER TABLE {table} RENAME TO unreadable"
        )))
        .execute(&w.pool)
        .await
        .unwrap();
        // Rename the views of the table held by triggers and constraints too.
        let (status, body) = w.inference(&key.key).await;
        assert_eq!(status, 503, "{table}");
        assert!(
            !body.to_string().contains("absent"),
            "{table}: refused before the model was looked up"
        );
        let (status, _) = w.call(&key.key, "GET", "/api/endpoints", Value::Null).await;
        assert_eq!(status, 503, "{table}");
    }
    let w = World::new().await;
    let key = w.issue("personal", &w.a).await;
    sqlx::query("UPDATE api_keys SET expires_at='not a time'")
        .execute(&w.pool)
        .await
        .unwrap();
    assert_eq!(w.inference(&key.key).await.0, 503);
}

/// ⑥: joining again revives nothing.
#[tokio::test]
async fn joining_again_does_not_revive_a_key() {
    let w = World::new().await;
    let k = keys(&w).await;
    let member = format!("/api/organizations/{}/members/{}", w.a, w.y.id);
    root(&w, "DELETE", &member, Value::Null).await;
    assert_eq!(verdict(&w, &k.b).await, ALL);
    w.join(&w.a, &w.y, "member").await;
    assert_eq!(verdict(&w, &k.a).await, NONE);
    assert!(w.infers(&w.issue("shared", &w.a).await.key).await);
    for key in &k.a {
        assert!(
            sqlx::query("UPDATE api_keys SET revoked_at=NULL WHERE id=?")
                .bind(&key.id)
                .execute(&w.pool)
                .await
                .is_err(),
            "revocation is final in the database"
        );
    }
}

/// ⑧: archiving ends memberships, invitations and keys together or not at all.
#[tokio::test]
async fn archive_revokes_every_key_atomically() {
    let w = World::new().await;
    let k = keys(&w).await;
    let invite = format!("/api/organizations/{}/invitations", w.a);
    root(
        &w,
        "POST",
        &invite,
        json!({"email":"new@example.org","role":"member"}),
    )
    .await;
    let snapshot = "SELECT (SELECT count(*) FROM organizations WHERE state='active')*1000000
        +(SELECT count(*) FROM organization_memberships)*10000
        +(SELECT count(*) FROM organization_invitations)*1000
        +(SELECT count(*) FROM api_keys WHERE revoked_at IS NULL)*100
        +(SELECT count(*) FROM management_events)+(SELECT count(*) FROM organization_events)";
    let before = w.count(snapshot).await;
    let archive = format!("/api/organizations/{}/archive", w.a);
    // SQLite trigger definitions cannot bind parameters. Interpolate only a typed UUID.
    let shared = uuid::Uuid::parse_str(&k.a[1].id).unwrap();
    for trigger in [
        format!("BEFORE UPDATE OF revoked_at ON api_keys WHEN NEW.id='{shared}' BEGIN SELECT RAISE(ABORT,'interrupted'); END"),
        "BEFORE INSERT ON management_events BEGIN SELECT RAISE(ABORT,'audit unavailable'); END".into(),
        "BEFORE INSERT ON organization_events WHEN NEW.action='archive' BEGIN SELECT RAISE(ABORT,'audit unavailable'); END".into(),
    ] {
        w.inject(&trigger).await;
        let (status, _) = w
            .call(&w.root.jwt, "POST", &archive, json!({"name":"East"}))
            .await;
        assert_eq!(status, 500);
        w.clear_injection().await;
        assert_eq!(w.count(snapshot).await, before);
        assert_eq!(verdict(&w, &k.a).await, ALL);
    }
    let members = format!("/api/organizations/{}/members", w.a);
    let (_, impact) = w.call(&w.root.jwt, "GET", &members, Value::Null).await;
    assert_eq!(impact["active_api_keys"], 2);
    let (_, impact) = w.call(&w.manager.jwt, "GET", &members, Value::Null).await;
    assert!(impact["active_api_keys"].is_null());
    root(&w, "POST", &archive, json!({"name":"East"})).await;
    assert_eq!(verdict(&w, &k.a).await, NONE);
    assert_eq!(verdict(&w, &k.b).await, ALL);
    let revoked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM management_events WHERE action='revoke' AND organization_id=?",
    )
    .bind(&w.a)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert_eq!(revoked, 2);
    let restore = format!("/api/organizations/{}/restore", w.a);
    root(&w, "POST", &restore, json!({"user_id":w.owner.id})).await;
    assert_eq!(verdict(&w, &k.a).await, NONE);
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM organization_memberships WHERE organization_id=?")
            .bind(&w.a)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert_eq!(left, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM organization_invitations")
            .await,
        0
    );
}
