//! Issue #1031, work order unit 6: issue, attribution, listing and expiry.

use crate::support::api_keys::{unattributed, World, KEYS};
use chrono::{DateTime, Duration, Utc};
use llmlb::common::auth::ApiKeyPermission;
use serde_json::{json, Value};

fn time(value: &Value) -> DateTime<Utc> {
    value.as_str().unwrap().parse().unwrap()
}

/// ①②⑨: issuer, user, organization and kind agree in every view, and the
/// plaintext appears only in the response that created the key.
#[tokio::test]
async fn issue_and_list_agree_on_attribution() {
    let w = World::new().await;
    for (kind, organization) in [
        ("personal", &w.a),
        ("shared", &w.a),
        ("personal", &w.b),
        ("shared", &w.b),
    ] {
        let request = w.request(kind, organization);
        let (status, headers, body) = w.send(&w.x.jwt, "POST", KEYS, request).await;
        assert_eq!(status, 201);
        assert_eq!(headers["cache-control"], "no-store");
        let key = body["key"].as_str().unwrap().to_string();
        let (status, list) = w.call(&w.root.jwt, "GET", KEYS, Value::Null).await;
        assert_eq!(status, 200);
        assert!(!list.to_string().contains(&key));
        let listed = list["api_keys"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == body["id"])
            .unwrap();
        for view in [&body, listed] {
            assert_eq!(view["kind"], kind);
            assert_eq!(view["user"]["id"], w.y.id);
            assert_eq!(view["user"]["name"], w.y.name);
            assert_eq!(view["organization"]["id"], *organization);
            assert_eq!(view["issuer"]["id"], w.x.id);
            assert_eq!(view["state"], "active");
        }
        assert!(listed["key_prefix"].as_str().unwrap().starts_with("sk_"));
        assert!(listed["last_used_at"].is_null());
        assert!(w.infers(&key).await);
        // The last use is stored without delaying the request.
        let mut used = false;
        for _ in 0..100 {
            let (_, list) = w.call(&w.root.jwt, "GET", KEYS, Value::Null).await;
            used = list["api_keys"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["id"] == body["id"] && item["last_used_at"].is_string());
            if used {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(used);
    }
}

/// ①: only an active membership of the user can be an attribution.
#[tokio::test]
async fn issue_rejects_invalid_attribution() {
    let w = World::new().await;
    let mut cases = Vec::new();
    for (field, value) in [
        ("user_id", json!(w.outsider.id)),
        ("user_id", json!(uuid::Uuid::new_v4())),
        ("organization_id", json!(uuid::Uuid::new_v4())),
        ("user_id", Value::Null),
        ("organization_id", Value::Null),
        ("kind", Value::Null),
        ("kind", json!("team")),
        ("permissions", json!([])),
        ("permissions", Value::Null),
        ("name", json!("  ")),
        ("created_by", json!(w.root.id)),
        ("issuer", json!(w.root.id)),
        ("scopes", json!(["openai"])),
    ] {
        let mut request = w.request("personal", &w.a);
        request[field] = value;
        cases.push((field, request));
    }
    for (field, request) in cases {
        let (status, body) = w.call(&w.x.jwt, "POST", KEYS, request).await;
        assert!(matches!(status, 400 | 422), "{field}: {status}");
        assert!(body["key"].is_null());
    }
    sqlx::query("UPDATE organizations SET state='archived' WHERE id=?")
        .bind(&w.b)
        .execute(&w.pool)
        .await
        .unwrap();
    let (status, _) = w
        .call(&w.x.jwt, "POST", KEYS, w.request("shared", &w.b))
        .await;
    assert_eq!(status, 400);
    assert_eq!(w.count("SELECT count(*) FROM api_keys").await, 0);
}

/// ②: only a current global administrator issues, lists, updates or revokes.
#[tokio::test]
async fn key_administration_requires_a_global_administrator() {
    let w = World::new().await;
    let key = w.issue("personal", &w.a).await;
    let path = format!("{KEYS}/{}", key.id);
    for account in [&w.y, &w.manager, &w.owner, &w.outsider] {
        let mut own = w.request("personal", &w.a);
        own["user_id"] = json!(account.id);
        for (method, path, input) in [
            ("GET", KEYS, Value::Null),
            ("POST", KEYS, own),
            ("PUT", path.as_str(), json!({"name":"renamed"})),
            ("DELETE", path.as_str(), Value::Null),
        ] {
            let (status, body) = w.call(&account.jwt, method, path, input).await;
            assert_eq!(status, 403, "{} {method}", account.name);
            assert!(!body.to_string().contains(&key.id));
        }
    }
    // A key never administers keys, whatever permissions it carries.
    let mut request = w.request("personal", &w.a);
    request["permissions"] = json!(["api_keys.manage", "users.manage"]);
    let delegate = w.issue_with(request).await;
    assert_eq!(w.call(&delegate.key, "GET", KEYS, Value::Null).await.0, 401);
    assert_eq!(w.state(&key.id).await, "active");
}

/// ①②: an update cannot change issuer, attribution or permissions.
#[tokio::test]
async fn update_keeps_attribution_and_limits() {
    let w = World::new().await;
    let key = w.issue("personal", &w.a).await;
    let path = format!("{KEYS}/{}", key.id);
    for (field, value) in [
        ("created_by", json!(w.root.id)),
        ("user_id", json!(w.manager.id)),
        ("organization_id", json!(w.b)),
        ("kind", json!("shared")),
        ("permissions", json!(["users.manage"])),
        ("expires_at", json!("2099-01-01T00:00:00Z")),
        ("expires_in_days", json!(366)),
        ("expires_in_days", json!(0)),
    ] {
        let mut request = json!({"name":"changed"});
        request[field] = value;
        let (status, _) = w.call(&w.x.jwt, "PUT", &path, request).await;
        assert!(matches!(status, 400 | 422), "{field}: {status}");
    }
    // The limit counts from issue, so repeated updates cannot extend a key forever.
    sqlx::query("UPDATE api_keys SET created_at=? WHERE id=?")
        .bind((Utc::now() - Duration::days(80)).to_rfc3339())
        .bind(&key.id)
        .execute(&w.pool)
        .await
        .unwrap();
    let (status, body) = w
        .call(
            &w.root.jwt,
            "PUT",
            &path,
            json!({"name":"changed","expires_in_days":365}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(body["name"], "changed");
    assert_eq!(
        time(&body["expires_at"]) - time(&body["created_at"]),
        Duration::days(365)
    );
    assert_eq!(body["issuer"]["id"], w.x.id);
    assert_eq!(body["user"]["id"], w.y.id);
    assert_eq!(body["organization"]["id"], w.a);
    assert!(body["key"].is_null());
    let (status, _) = w
        .call(&w.x.jwt, "PUT", &path, json!({"expires_in_days":30}))
        .await;
    assert_eq!(status, 400, "an expiry in the past is not an update");
    for column in ["created_by", "user_id", "organization_id", "kind"] {
        assert!(
            sqlx::query(&format!("UPDATE api_keys SET {column}=NULL WHERE id=?"))
                .bind(&key.id)
                .execute(&w.pool)
                .await
                .is_err(),
            "{column} is fixed in the database"
        );
    }
}

/// ④: expiry is mandatory, at most 365 days, and exclusive at the boundary.
#[tokio::test]
async fn expiry_is_required_and_bounded() {
    let w = World::new().await;
    for days in [Value::Null, json!(0), json!(-1), json!(366), json!(100_000)] {
        let mut request = w.request("shared", &w.a);
        request["expires_in_days"] = days.clone();
        let (status, _) = w.call(&w.x.jwt, "POST", KEYS, request).await;
        assert_eq!(status, 400, "{days}");
    }
    let mut request = w.request("shared", &w.a);
    request.as_object_mut().unwrap().remove("expires_in_days");
    assert_eq!(w.call(&w.x.jwt, "POST", KEYS, request).await.0, 400);
    for days in [1, 30, 90, 365] {
        let mut request = w.request("shared", &w.a);
        request["expires_in_days"] = json!(days);
        let key = w.issue_with(request).await;
        // A year is 365 days even when the period contains 29 February.
        assert_eq!(
            time(&key.body["expires_at"]) - time(&key.body["created_at"]),
            Duration::days(days)
        );
        assert!(w.infers(&key.key).await);
        for (at, state, usable) in [
            (Utc::now() + Duration::seconds(30), "active", true),
            (Utc::now(), "expired", false),
        ] {
            sqlx::query("UPDATE api_keys SET expires_at=? WHERE id=?")
                .bind(at.to_rfc3339())
                .bind(&key.id)
                .execute(&w.pool)
                .await
                .unwrap();
            assert_eq!(w.infers(&key.key).await, usable);
            assert_eq!(w.state(&key.id).await, state);
        }
        // An expired key cannot be brought back.
        let (status, _) = w
            .call(
                &w.x.jwt,
                "PUT",
                &format!("{KEYS}/{}", key.id),
                json!({"expires_in_days":365}),
            )
            .await;
        assert_eq!(status, 409);
    }
}

/// ①②: an organization administrator sees both kinds of the selected
/// organization only, without the issuer. Others cannot tell it exists.
#[tokio::test]
async fn organization_list_is_scoped_and_hides_the_issuer() {
    let w = World::new().await;
    let personal = w.issue("personal", &w.a).await;
    let shared = w.issue("shared", &w.a).await;
    let other = w.issue("shared", &w.b).await;
    let old = unattributed(
        &w.pool,
        "before",
        w.x.id.parse().unwrap(),
        None,
        vec![ApiKeyPermission::OpenaiInference],
    )
    .await
    .unwrap();
    let a = format!("/api/organizations/{}/api-keys", w.a);
    let b = format!("/api/organizations/{}/api-keys", w.b);
    let (status, body) = w.call(&w.manager.jwt, "GET", &a, Value::Null).await;
    assert_eq!(status, 200);
    let keys = body["api_keys"].as_array().unwrap();
    let mut kinds: Vec<_> = keys.iter().map(|k| k["kind"].as_str().unwrap()).collect();
    kinds.sort();
    assert_eq!(kinds, ["personal", "shared"]);
    let text = body.to_string();
    assert!(text.contains(&personal.id) && text.contains(&shared.id));
    for hidden in [
        other.id.as_str(),
        &old.id.to_string(),
        &w.b,
        &w.x.id,
        &w.x.name,
        "issuer",
    ] {
        assert!(!text.contains(hidden), "{hidden}");
    }
    let (status, unknown) = w
        .call(
            &w.manager.jwt,
            "GET",
            "/api/organizations/none/api-keys",
            Value::Null,
        )
        .await;
    assert_eq!(status, 404);
    // Switching to B, where the manager is only a member, returns nothing of A or B.
    assert_eq!(
        w.call(&w.manager.jwt, "GET", &b, Value::Null).await,
        (404, unknown.clone())
    );
    for account in [&w.y, &w.outsider] {
        assert_eq!(
            w.call(&account.jwt, "GET", &a, Value::Null).await,
            (404, unknown.clone())
        );
    }
    sqlx::query(
        "UPDATE organization_memberships SET role='member' WHERE organization_id=? AND user_id=?",
    )
    .bind(&w.a)
    .bind(&w.manager.id)
    .execute(&w.pool)
    .await
    .unwrap();
    assert_eq!(
        w.call(&w.manager.jwt, "GET", &a, Value::Null).await,
        (404, unknown)
    );
    // Only global administrators see keys whose attribution cannot be proven.
    let (_, all) = w.call(&w.root.jwt, "GET", KEYS, Value::Null).await;
    let legacy = all["api_keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|key| key["id"] == old.id.to_string())
        .unwrap();
    assert!(legacy["kind"].is_null() && legacy["user"].is_null());
    assert!(legacy["organization"].is_null());
    assert!(w.infers(&old.key).await, "existing keys keep working");
}

/// ③: service accounts have no password, cannot sign in and cannot be invited.
#[tokio::test]
async fn service_account_uses_keys_but_never_signs_in() {
    let w = World::new().await;
    let path = "/api/service-accounts";
    let input = json!({"name":"nightly-batch","organization_ids":[w.a]});
    for account in [&w.manager, &w.owner, &w.y] {
        assert_eq!(
            w.call(&account.jwt, "POST", path, input.clone()).await.0,
            403
        );
    }
    for invalid in [
        json!({"name":"bot@example.org","organization_ids":[w.a]}),
        json!({"name":" ","organization_ids":[w.a]}),
        json!({"name":"none","organization_ids":[]}),
        json!({"name":"unknown","organization_ids":[uuid::Uuid::new_v4()]}),
        json!({"name":"password","organization_ids":[w.a],"password":"secret-password"}),
    ] {
        let (status, _) = w.call(&w.x.jwt, "POST", path, invalid).await;
        assert!(matches!(status, 400 | 422));
    }
    let (status, created) = w.call(&w.x.jwt, "POST", path, input).await;
    assert_eq!(status, 201);
    let id = created["user"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["user"]["service"], true);
    for password in ["", "nightly-batch", "unused"] {
        let (status, _) = w
            .call(
                "",
                "POST",
                "/api/auth/login",
                json!({"username":"nightly-batch","password":password}),
            )
            .await;
        assert_eq!(status, 401);
    }
    for change in [
        json!({"password":"Password-1234"}),
        json!({"role":"admin"}),
        json!({"username":"bot@example.org"}),
        json!({"email":"bot@example.org"}),
    ] {
        let (status, _) = w
            .call(&w.x.jwt, "PUT", &format!("/api/users/{id}"), change)
            .await;
        assert_eq!(status, 400);
    }
    let (status, _) = w
        .call(
            &w.manager.jwt,
            "POST",
            &format!("/api/organizations/{}/invitations", w.a),
            json!({"email":"nightly-batch","role":"member"}),
        )
        .await;
    assert_eq!(status, 400);
    let mut request = w.request("shared", &w.a);
    request["user_id"] = json!(id);
    let key = w.issue_with(request).await;
    assert_eq!(key.body["user"]["service"], true);
    assert!(w.infers(&key.key).await);
    let mut request = w.request("shared", &w.b);
    request["user_id"] = json!(id);
    assert_eq!(w.call(&w.x.jwt, "POST", KEYS, request).await.0, 400);
}

/// ③: a service account never counts as the last organization administrator.
#[tokio::test]
async fn service_account_is_not_the_last_administrator() {
    let w = World::new().await;
    let (_, created) = w
        .call(
            &w.x.jwt,
            "POST",
            "/api/service-accounts",
            json!({"name":"batch","organization_ids":[w.b]}),
        )
        .await;
    let id = created["user"]["id"].as_str().unwrap();
    let members = format!("/api/organizations/{}/members", w.b);
    let (status, _) = w
        .call(
            &w.x.jwt,
            "PUT",
            &format!("{members}/{id}"),
            json!({"role":"admin"}),
        )
        .await;
    assert_eq!(status, 204);
    let owner = format!("{members}/{}", w.owner.id);
    for (method, input) in [("PUT", json!({"role":"member"})), ("DELETE", Value::Null)] {
        assert_eq!(w.call(&w.x.jwt, method, &owner, input).await.0, 409);
    }
    // Restoring or creating with a service account alone would leave nobody to sign in.
    let archive = format!("/api/organizations/{}", w.b);
    let (status, _) = w
        .call(
            &w.x.jwt,
            "POST",
            &format!("{archive}/archive"),
            json!({"name":"West"}),
        )
        .await;
    assert_eq!(status, 204);
    let (status, _) = w
        .call(
            &w.x.jwt,
            "POST",
            &format!("{archive}/restore"),
            json!({"user_id":id}),
        )
        .await;
    assert_eq!(status, 400);
    let (status, _) = w
        .call(
            &w.x.jwt,
            "POST",
            "/api/organizations",
            json!({"name":"North","administrators":[{"user_id":id}]}),
        )
        .await;
    assert_eq!(status, 400);
}
