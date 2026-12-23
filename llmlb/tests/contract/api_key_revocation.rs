//! Issue #1031, work order unit 7: who may stop or revoke which key.

use crate::support::api_keys::{unattributed, World, KEYS};
use llmlb::common::auth::ApiKeyPermission;
use serde_json::{json, Value};

/// ②: a global administrator revokes either kind issued by someone else.
#[tokio::test]
async fn global_administrator_revokes_both_kinds() {
    let w = World::new().await;
    for kind in ["personal", "shared"] {
        let key = w.issue(kind, &w.a).await;
        let other = w.issue(kind, &w.a).await;
        assert!(w.infers(&key.key).await);
        let path = format!("{KEYS}/{}", key.id);
        assert_eq!(
            w.call(&w.root.jwt, "DELETE", &path, Value::Null).await.0,
            204
        );
        assert!(!w.infers(&key.key).await);
        assert!(!w.manages(&key.key).await);
        assert!(w.infers(&other.key).await);
        assert_eq!(w.state(&key.id).await, "revoked");
        assert_eq!(
            w.call(&w.root.jwt, "DELETE", &path, Value::Null).await.0,
            409
        );
        assert_eq!(
            w.call(&w.x.jwt, "PUT", &path, json!({"name":"again"}))
                .await
                .0,
            409
        );
    }
    let old = unattributed(
        &w.pool,
        "before",
        w.x.id.parse().unwrap(),
        None,
        vec![ApiKeyPermission::OpenaiInference],
    )
    .await
    .unwrap();
    let path = format!("{KEYS}/{}", old.id);
    assert_eq!(
        w.call(&w.root.jwt, "DELETE", &path, Value::Null).await.0,
        204
    );
    assert!(!w.infers(&old.key).await);
    assert_eq!(
        w.call(
            &w.root.jwt,
            "DELETE",
            &format!("{KEYS}/{}", uuid::Uuid::new_v4()),
            Value::Null
        )
        .await
        .0,
        404
    );
}

/// ②: an organization administrator stops only an active shared key of the
/// organization in the request, judged by the role held now.
#[tokio::test]
async fn organization_administrator_stops_only_own_shared_keys() {
    let w = World::new().await;
    let shared = w.issue("shared", &w.a).await;
    let second = w.issue("shared", &w.a).await;
    let personal = w.issue("personal", &w.a).await;
    let foreign = w.issue("shared", &w.b).await;
    let stop = |organization: &str, id: &str| {
        format!("/api/organizations/{organization}/api-keys/{id}/stop")
    };
    for (account, path, expected) in [
        (&w.manager, stop(&w.a, &personal.id), 403),
        (&w.manager, stop(&w.a, &foreign.id), 404),
        (&w.manager, stop(&w.b, &foreign.id), 404),
        (&w.manager, stop(&w.b, &shared.id), 404),
        (&w.y, stop(&w.a, &shared.id), 404),
        (&w.outsider, stop(&w.a, &shared.id), 404),
    ] {
        assert_eq!(
            w.call(&account.jwt, "POST", &path, Value::Null).await.0,
            expected
        );
    }
    for key in [&shared, &second, &personal, &foreign] {
        assert!(w.infers(&key.key).await);
    }
    let path = stop(&w.a, &shared.id);
    assert_eq!(
        w.call(&w.manager.jwt, "POST", &path, Value::Null).await.0,
        204
    );
    assert!(!w.infers(&shared.key).await);
    assert!(!w.manages(&shared.key).await);
    assert_eq!(w.state(&shared.id).await, "revoked");
    for key in [&second, &personal, &foreign] {
        assert!(w.infers(&key.key).await);
    }
    assert_eq!(
        w.call(&w.manager.jwt, "POST", &path, Value::Null).await.0,
        409
    );
    // Demotion between opening the confirmation and confirming it.
    sqlx::query(
        "UPDATE organization_memberships SET role='member' WHERE organization_id=? AND user_id=?",
    )
    .bind(&w.a)
    .bind(&w.manager.id)
    .execute(&w.pool)
    .await
    .unwrap();
    let path = stop(&w.a, &second.id);
    assert_eq!(
        w.call(&w.manager.jwt, "POST", &path, Value::Null).await.0,
        404
    );
    assert!(w.infers(&second.key).await);
}

/// ②⑨: without its audit record no key change happens and no plaintext is returned.
#[tokio::test]
async fn key_changes_require_their_audit_record() {
    let w = World::new().await;
    let key = w.issue("shared", &w.a).await;
    let path = format!("{KEYS}/{}", key.id);
    let stop = format!("/api/organizations/{}/api-keys/{}/stop", w.a, key.id);
    let before = w.count("SELECT count(*) FROM management_events").await;
    w.inject(
        "BEFORE INSERT ON management_events BEGIN SELECT RAISE(ABORT,'audit unavailable'); END",
    )
    .await;
    for (token, method, path, input) in [
        (&w.x.jwt, "POST", KEYS, w.request("shared", &w.a)),
        (&w.x.jwt, "PUT", path.as_str(), json!({"name":"renamed"})),
        (&w.x.jwt, "DELETE", path.as_str(), Value::Null),
        (&w.manager.jwt, "POST", stop.as_str(), Value::Null),
    ] {
        let (status, body) = w.call(token, method, path, input).await;
        assert_eq!(status, 500, "{method}");
        assert!(!body.to_string().contains("sk_"));
    }
    w.clear_injection().await;
    assert_eq!(w.count("SELECT count(*) FROM api_keys").await, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM management_events").await,
        before
    );
    assert_eq!(w.state(&key.id).await, "active");
    assert!(w.infers(&key.key).await);
}

/// ⑨: each change records actor, target and values, and never the secret.
#[tokio::test]
async fn key_changes_are_recorded_without_secrets() {
    let w = World::new().await;
    let key = w.issue("shared", &w.a).await;
    let path = format!("{KEYS}/{}", key.id);
    w.call(&w.root.jwt, "PUT", &path, json!({"name":"renamed"}))
        .await;
    w.call(
        &w.manager.jwt,
        "POST",
        &format!("/api/organizations/{}/api-keys/{}/stop", w.a, key.id),
        Value::Null,
    )
    .await;
    let events: Vec<(String, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT actor_id,action,organization_id,before_json,after_json FROM management_events
         WHERE target_type='api_key' AND target_id=? ORDER BY id",
    )
    .bind(&key.id)
    .fetch_all(&w.pool)
    .await
    .unwrap();
    let summary: Vec<_> = events
        .iter()
        .map(|event| (event.0.as_str(), event.1.as_str()))
        .collect();
    assert_eq!(
        summary,
        [
            (w.x.id.as_str(), "issue"),
            (w.root.id.as_str(), "update"),
            (w.manager.id.as_str(), "stop"),
        ]
    );
    let hash: String = sqlx::query_scalar("SELECT key_hash FROM api_keys WHERE id=?")
        .bind(&key.id)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    for (index, (_, _, organization, before, after)) in events.iter().enumerate() {
        assert_eq!(*organization, w.a);
        assert_eq!(before.is_none(), index == 0);
        let after: Value = serde_json::from_str(after).unwrap();
        assert_eq!(after["issuer_id"], w.x.id);
        assert_eq!(after["user_id"], w.y.id);
        assert_eq!(after["revoked_at"].is_string(), index == 2);
        for text in [before.clone().unwrap_or_default(), after.to_string()] {
            assert!(!text.contains(&key.key) && !text.contains(&hash));
        }
    }
    assert!(
        sqlx::query("DELETE FROM management_events")
            .execute(&w.pool)
            .await
            .is_err(),
        "the record has no expiry and cannot be removed"
    );
    assert!(sqlx::query("UPDATE management_events SET actor_id='other'")
        .execute(&w.pool)
        .await
        .is_err());
}
