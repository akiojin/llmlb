#[path = "../support/organization.rs"]
mod helpers;
use helpers::*;
use llmlb::common::auth::UserRole;
use serde_json::{json, Value};

#[tokio::test]
async fn requires_current_global_admin() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (id, token) = identity(&pool, "admin", UserRole::Admin).await;
    let (_, viewer) = identity(&pool, "viewer", UserRole::Viewer).await;
    let (other_id, other) = identity(&pool, "other", UserRole::Admin).await;
    let key = crate::support::api_keys::unattributed(
        &pool,
        "management",
        other_id.parse().unwrap(),
        None,
        vec![llmlb::common::auth::ApiKeyPermission::UsersManage],
    )
    .await
    .unwrap();
    assert_eq!(
        call(&app, &other, "GET", PATH, Value::Null).await.1,
        json!({"organizations":[],"capacity_supported":false})
    );
    sqlx::query("UPDATE users SET role='viewer' WHERE id=?")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    let input = json!({"name":"Org","administrators":[{"user_id":id}]});
    for (auth, status) in [
        ("", 401),
        (key.key.as_str(), 401),
        (&viewer[..], 403),
        (&token[..], 403),
    ] {
        for (method, path) in [
            ("GET", PATH),
            ("GET", "/api/organizations/unknown"),
            ("POST", PATH),
        ] {
            assert_eq!(
                call(&app, auth, method, path, input.clone()).await.0,
                status
            );
        }
    }
    assert_eq!(counts(&pool).await, (0, 0, 3, 0));
    assert_eq!(
        call(
            &app,
            &other,
            "GET",
            "/api/organizations/unknown",
            Value::Null
        )
        .await
        .0,
        404
    );
}

#[tokio::test]
async fn direct_creation_and_first_sign_in() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (_, token) = identity(&pool, "admin", UserRole::Admin).await;
    let (id, viewer) = identity(&pool, "viewer", UserRole::Viewer).await;
    sqlx::query("INSERT INTO organizations VALUES ('prior','Prior','prior','active')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO organization_memberships VALUES ('prior',?,'member')")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    let username = "initial@example.org";
    let input = json!({"name":"　Ａ支店 ","administrators":[{"user_id":id},{"username":username}]});
    let (status, created) = call(&app, &token, "POST", PATH, input.clone()).await;
    assert_eq!(status, 201);
    assert_eq!(counts(&pool).await, (2, 3, 3, 1));
    let prior: String = sqlx::query_scalar(
        "SELECT role FROM organization_memberships
        WHERE organization_id='prior' AND user_id=?",
    )
    .bind(&id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(prior, "member");
    let org = &created["organization"];
    assert_eq!(org["name"], "Ａ支店");
    assert_eq!(org["capacity_supported"], false);
    assert_eq!(created["initial_passwords"].as_array().unwrap().len(), 1);
    let secret = created["initial_passwords"][0]["generated_password"]
        .as_str()
        .unwrap();
    let path = format!("{PATH}/{}", org["id"].as_str().unwrap());
    let (status, detail) = call(&app, &token, "GET", &path, Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(&detail["organization"], org);
    assert_eq!(detail["administrator_ids"].as_array().unwrap().len(), 2);
    let event: String = sqlx::query_scalar(
        "SELECT after_json FROM organization_events WHERE action='create' AND before_json IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!event.contains(secret));
    assert!(serde_json::from_str::<Value>(&event).unwrap() == detail);
    let (_, list) = call(&app, &token, "GET", PATH, Value::Null).await;
    assert!(!list.to_string().contains(secret));
    assert!(list["organizations"].as_array().unwrap().contains(org));
    let (status, retry) = call(&app, &token, "POST", PATH, input).await;
    assert_eq!(status, 409);
    assert!(!retry.to_string().contains(secret));
    assert_eq!(call(&app, &viewer, "GET", PATH, Value::Null).await.0, 403);
    let login = json!({"username":username,"password":secret});
    let (status, session) = call(&app, "", "POST", "/api/auth/login", login.clone()).await;
    assert_eq!(status, 200);
    let jwt = session["token"].as_str().unwrap();
    let (status, denial) = call(&app, jwt, "GET", PATH, Value::Null).await;
    assert_eq!(status, 403);
    assert_eq!(denial["error"], "password_change_required");
    let new_password = format!("Aa1{}", llmlb::auth::generate_random_token(24));
    assert_eq!(
        call(
            &app,
            jwt,
            "PUT",
            "/api/auth/change-password",
            json!({"current_password":secret,"new_password":new_password})
        )
        .await
        .0,
        200
    );
    assert_eq!(
        call(&app, "", "POST", "/api/auth/login", login).await.0,
        401
    );
    assert_eq!(
        call(
            &app,
            "",
            "POST",
            "/api/auth/login",
            json!({"username":username,"password":new_password})
        )
        .await
        .0,
        200
    );
}

#[tokio::test]
async fn membership_lifecycle() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (root, owner) = identity(&pool, "root", UserRole::Admin).await;
    let (admin, manager) = identity(&pool, "admin@example.org", UserRole::Viewer).await;
    let (person, viewer) = identity(&pool, "user@example.org", UserRole::Viewer).await;
    let (_, org) = call(
        &app,
        &owner,
        "POST",
        PATH,
        json!({"name":"East","administrators":[{"user_id":admin}]}),
    )
    .await;
    let id = org["organization"]["id"].as_str().unwrap();
    let base = format!("{PATH}/{id}");
    let members = format!("{base}/members");
    let invites = format!("{base}/invitations");
    let me = "/api/me/organizations";
    assert_eq!(
        call(&app, &viewer, "GET", &members, Value::Null).await.0,
        404
    );
    assert_eq!(
        call(&app, &manager, "GET", &members, Value::Null).await.0,
        200
    );
    let invitation = json!({"email":"user@example.org","role":"member"});
    assert_eq!(
        call(&app, &manager, "POST", &invites, invitation).await.0,
        201
    );
    let (_, mine) = call(&app, &viewer, "GET", me, Value::Null).await;
    assert_eq!(mine["memberships"], json!([]));
    let accept = format!(
        "/api/me/invitations/{}/accept",
        mine["invitations"][0]["id"].as_str().unwrap()
    );
    assert_eq!(
        call(&app, &owner, "POST", &accept, Value::Null).await.0,
        404
    );
    assert_eq!(
        call(&app, &owner, "PUT", &base, json!({"name":"West"}))
            .await
            .0,
        200
    );
    assert_eq!(
        call(&app, &viewer, "GET", me, Value::Null).await.1["invitations"][0]["name"],
        "West"
    );
    assert_eq!(
        call(&app, &viewer, "POST", &accept, Value::Null).await.0,
        204
    );
    assert_eq!(
        call(&app, &viewer, "POST", &accept, Value::Null).await.0,
        404
    );
    assert_eq!(
        call(&app, &viewer, "GET", me, Value::Null).await.1["memberships"][0]["state"],
        "active"
    );
    assert_eq!(
        call(&app, &viewer, "GET", me, Value::Null).await.1["memberships"][0]["role"],
        "member"
    );
    assert_eq!(
        call(&app, &viewer, "GET", &members, Value::Null).await.0,
        404
    );
    assert_eq!(
        call(
            &app,
            &manager,
            "DELETE",
            &format!("{members}/{admin}"),
            Value::Null
        )
        .await
        .0,
        409
    );
    assert_eq!(
        call(
            &app,
            &manager,
            "PUT",
            &format!("{members}/{person}"),
            json!({"role":"admin"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        call(
            &app,
            &viewer,
            "DELETE",
            &format!("{members}/{admin}"),
            Value::Null
        )
        .await
        .0,
        204
    );
    assert_eq!(
        call(&app, &manager, "GET", &members, Value::Null).await.0,
        404
    );
    assert_eq!(
        call(
            &app,
            &owner,
            "POST",
            &format!("{base}/archive"),
            json!({"name":"East"})
        )
        .await
        .0,
        409
    );
    assert_eq!(
        call(
            &app,
            &owner,
            "POST",
            &format!("{base}/archive"),
            json!({"name":"WEST"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        call(&app, &viewer, "GET", me, Value::Null).await.1["memberships"],
        json!([])
    );
    assert_eq!(
        call(
            &app,
            &owner,
            "POST",
            &format!("{base}/restore"),
            json!({"user_id":root})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        call(&app, &owner, "GET", &base, Value::Null).await.1["administrator_ids"],
        json!([root])
    );
}

#[tokio::test]
async fn invitation_limits_cancellation_and_expiry() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (id, owner) = identity(&pool, "root", UserRole::Admin).await;
    let (_, invitee) = identity(&pool, "user@example.org", UserRole::Viewer).await;
    let (_, org) = call(
        &app,
        &owner,
        "POST",
        PATH,
        json!({"name":"East","administrators":[{"user_id":id}]}),
    )
    .await;
    let path = format!(
        "{PATH}/{}/invitations",
        org["organization"]["id"].as_str().unwrap()
    );
    let invitation = json!({"email":"user@example.org","role":"member"});
    for cancel in [true, false] {
        assert_eq!(
            call(&app, &owner, "POST", &path, invitation.clone())
                .await
                .0,
            201
        );
        let (_, mine) = call(&app, &invitee, "GET", "/api/me/organizations", Value::Null).await;
        let key = mine["invitations"][0]["id"].as_str().unwrap();
        if cancel {
            assert_eq!(
                call(
                    &app,
                    &owner,
                    "DELETE",
                    &format!("{path}/{key}"),
                    Value::Null
                )
                .await
                .0,
                204
            );
        } else {
            sqlx::query("UPDATE organization_invitations SET expires_at=0")
                .execute(&pool)
                .await
                .unwrap();
        }
        assert_eq!(
            call(
                &app,
                &invitee,
                "POST",
                &format!("/api/me/invitations/{key}/accept"),
                Value::Null
            )
            .await
            .0,
            404
        );
    }
    for i in 0..=20 {
        let invitation = json!({"email":format!("user{i}@example.org"),"role":"member"});
        assert_eq!(
            call(&app, &owner, "POST", &path, invitation).await.0,
            if i < 20 { 201 } else { 409 }
        );
    }
    assert_eq!(counts(&pool).await.1, 1);
}

#[tokio::test]
async fn approval_with_initial_assignment_and_deleted_admin() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (id, owner) = identity(&pool, "root", UserRole::Admin).await;
    let (other, deleted) = identity(&pool, "other", UserRole::Admin).await;
    let (_, org) = call(
        &app,
        &owner,
        "POST",
        PATH,
        json!({"name":"East","administrators":[{"user_id":id}]}),
    )
    .await;
    let request = llmlb::db::registration_requests::create(&pool, "alice@example.org", "unused")
        .await
        .unwrap();
    let path = format!("/api/registration-requests/{}/approve", request.id);
    let input = json!({"role":"viewer","organization_id":org["organization"]["id"],"organization_role":"member"});
    sqlx::query("DELETE FROM users WHERE id=?")
        .bind(&other)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(call(&app, &deleted, "GET", PATH, Value::Null).await.0, 401);
    assert_eq!(
        call(&app, &deleted, "POST", &path, input.clone()).await.0,
        401
    );
    assert_eq!(
        call(&app, &owner, "POST", &path, json!({"role":"viewer"}))
            .await
            .0,
        400
    );
    assert_eq!(call(&app, &owner, "POST", &path, input).await.0, 201);
    assert_eq!(counts(&pool).await, (1, 2, 2, 2));
}

#[tokio::test]
async fn new_user_can_consume_an_invitation_once() {
    use sha2::{Digest, Sha256};
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (id, owner) = identity(&pool, "root", UserRole::Admin).await;
    let (_, org) = call(
        &app,
        &owner,
        "POST",
        PATH,
        json!({"name":"East","administrators":[{"user_id":id}]}),
    )
    .await;
    let email = "new@example.org";
    let code = llmlb::auth::generate_random_token(32);
    llmlb::db::registration_requests::create(&pool, email, "unused")
        .await
        .unwrap();
    sqlx::query("INSERT INTO organization_invitations VALUES('i',?,?,'member',unixepoch()+300,?)")
        .bind(org["organization"]["id"].as_str().unwrap())
        .bind(email)
        .bind(Sha256::digest(code.as_bytes()).to_vec())
        .execute(&pool)
        .await
        .unwrap();
    let input =
        json!({"code":code,"password":format!("Aa1{}",llmlb::auth::generate_random_token(24))});
    assert_eq!(
        call(
            &app,
            "",
            "POST",
            "/api/auth/accept-invitation",
            input.clone()
        )
        .await
        .0,
        204
    );
    assert_eq!(
        call(&app, "", "POST", "/api/auth/accept-invitation", input)
            .await
            .0,
        400
    );
    assert!(llmlb::db::registration_requests::list(&pool)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(counts(&pool).await, (1, 2, 2, 3));
    let user = sqlx::query_scalar::<_, String>("SELECT id FROM users WHERE username=?")
        .bind(email)
        .fetch_one(&pool)
        .await
        .unwrap();
    let viewer = llmlb::auth::jwt::create_jwt(
        &user,
        UserRole::Viewer,
        &crate::support::lb::test_jwt_secret(),
        false,
        0,
    )
    .unwrap();
    assert_eq!(
        call(
            &app,
            &owner,
            "DELETE",
            &format!("/api/users/{user}"),
            Value::Null
        )
        .await
        .0,
        409
    );
    let org_id = org["organization"]["id"].as_str().unwrap();
    let (status, issued) = call(
        &app,
        &owner,
        "POST",
        "/api/me/api-keys",
        json!({"name":"membership","kind":"personal","user_id":user,"organization_id":org_id,
               "permissions":["openai.inference","openai.models.read"],"expires_in_days":90}),
    )
    .await;
    assert_eq!(status, 201);
    let key = issued["key"].as_str().unwrap();
    for removed in [false, true] {
        if removed {
            assert_eq!(
                call(
                    &app,
                    &owner,
                    "DELETE",
                    &format!("{PATH}/{org_id}/members/{user}"),
                    Value::Null
                )
                .await
                .0,
                204
            );
        }
        if removed {
            for (credential, path) in [
                (
                    viewer.as_str(),
                    "/api/dashboard/playground/chat/completions",
                ),
                (
                    viewer.as_str(),
                    "/api/dashboard/playground/images/generations",
                ),
                (
                    viewer.as_str(),
                    "/api/endpoints/00000000-0000-0000-0000-000000000000/chat/completions",
                ),
                (
                    viewer.as_str(),
                    "/api/endpoints/00000000-0000-0000-0000-000000000000/images/generations",
                ),
                (key, "/v1/chat/completions"),
                (key, "/v1/completions"),
                (key, "/v1/embeddings"),
                (key, "/v1/responses"),
                (key, "/v1/messages"),
                (key, "/v1/audio/transcriptions"),
                (key, "/v1/audio/speech"),
                (key, "/v1/images/generations"),
                (key, "/v1/images/edits"),
                (key, "/v1/images/variations"),
            ] {
                let (status, body) = call(&app, credential, "POST", path, json!({})).await;
                // Leaving revokes the key itself. The session stays valid without the right.
                let expected = if credential == key { 401 } else { 403 };
                assert_eq!(status, expected, "{path}");
                if path == "/v1/messages" {
                    assert_eq!(body["error"]["type"], "authentication_error");
                }
            }
        }
        for resource in [
            "request-history",
            "request-responses",
            "request-responses/export",
            "request-responses/1",
            "clients",
            "logs/lb",
            "stats/tokens",
        ] {
            assert_eq!(
                call(
                    &app,
                    &viewer,
                    "GET",
                    &format!("/api/dashboard/{resource}"),
                    Value::Null
                )
                .await
                .0,
                403,
                "{resource} removed={removed}"
            );
        }
    }
    assert_eq!(
        call(
            &app,
            &owner,
            "DELETE",
            &format!("/api/users/{user}"),
            Value::Null
        )
        .await
        .0,
        204
    );
}

// Return only the code for the first address in East. Never log the code or digest.
async fn seed_invitations(
    app: &axum::Router,
    pool: &sqlx::SqlitePool,
    owner: &str,
    owner_id: &str,
    addresses: &[&str],
) -> String {
    use sha2::{Digest, Sha256};
    let code = llmlb::auth::generate_random_token(32);
    for name in ["East", "West"] {
        let (_, created) = call(
            app,
            owner,
            "POST",
            PATH,
            json!({"name":name,"administrators":[{"user_id":owner_id}]}),
        )
        .await;
        let org = created["organization"]["id"].as_str().unwrap();
        for &address in addresses {
            let secret = if name == "East" && address == addresses[0] {
                code.clone()
            } else {
                llmlb::auth::generate_random_token(32)
            };
            sqlx::query(
                "INSERT INTO organization_invitations VALUES(?,?,?,'member',unixepoch()+300,?)",
            )
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(org)
            .bind(address)
            .bind(Sha256::digest(secret.as_bytes()).to_vec())
            .execute(pool)
            .await
            .unwrap();
        }
    }
    code
}

#[tokio::test]
async fn deletion_cancels_outstanding_invitations_atomically() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (owner_id, owner) = identity(&pool, "owner", UserRole::Admin).await;
    let email = "former@example.org";
    let (user, _) = identity(&pool, email, UserRole::Viewer).await;
    let code = seed_invitations(
        &app,
        &pool,
        &owner,
        &owner_id,
        &[email, "other@example.org"],
    )
    .await;
    let path = format!("/api/users/{user}");
    sqlx::query("CREATE TRIGGER fail_cancel BEFORE INSERT ON organization_events WHEN NEW.action='cancel' BEGIN SELECT RAISE(ABORT,'audit failed'); END").execute(&pool).await.unwrap();
    assert_eq!(
        call(&app, &owner, "DELETE", &path, Value::Null).await.0,
        500
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM organization_invitations")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    assert_eq!(counts(&pool).await.2, 2);
    sqlx::query("DROP TRIGGER fail_cancel")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(&app, &owner, "DELETE", &path, Value::Null).await.0,
        204
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM organization_invitations WHERE email=?")
            .bind(email)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM organization_invitations WHERE email='other@example.org'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM organization_events WHERE action='cancel' AND actor_id=?"
        )
        .bind(owner_id)
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
    let input =
        json!({"code":code,"password":format!("Aa1{}",llmlb::auth::generate_random_token(24))});
    assert_eq!(
        call(&app, "", "POST", "/api/auth/accept-invitation", input)
            .await
            .0,
        400
    );
    assert_eq!(counts(&pool).await.2, 1);
}

#[tokio::test]
async fn rename_invalidates_old_invitations_before_account_deletion() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (actor, admin) = identity(&pool, "owner", UserRole::Admin).await;
    let old = "previous@example.org";
    let new = "current@example.org";
    let (user, _) = identity(&pool, old, UserRole::Viewer).await;
    let path = format!("/api/users/{user}");
    let other = "notifications@example.org";
    let code = seed_invitations(&app, &pool, &admin, &actor, &[old, new, other]).await;
    assert_eq!(
        call(
            &app,
            &admin,
            "PUT",
            &path,
            json!({"username":old,"email":other})
        )
        .await
        .0,
        200
    );
    sqlx::query("CREATE TRIGGER refuse_cancel BEFORE INSERT ON organization_events WHEN NEW.action='cancel' BEGIN SELECT RAISE(ABORT,'audit unavailable'); END").execute(&pool).await.unwrap();
    let change = json!({"username":new});
    assert_eq!(
        call(&app, &admin, "PUT", &path, change.clone()).await.0,
        500
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT username FROM users WHERE id=?")
            .bind(&user)
            .fetch_one(&pool)
            .await
            .unwrap(),
        old
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM organization_invitations")
            .fetch_one(&pool)
            .await
            .unwrap(),
        6
    );
    sqlx::query("DROP TRIGGER refuse_cancel")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(call(&app, &admin, "PUT", &path, change).await.0, 200);
    let remaining = sqlx::query_scalar::<_, String>(
        "SELECT email FROM organization_invitations ORDER BY email",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, [new, new, other, other]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM organization_events WHERE action='cancel' AND actor_id=?"
        )
        .bind(&actor)
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
    assert_eq!(
        call(&app, &admin, "DELETE", &path, Value::Null).await.0,
        204
    );
    let input =
        json!({"code":code,"password":format!("Aa1{}",llmlb::auth::generate_random_token(24))});
    assert_eq!(
        call(&app, "", "POST", "/api/auth/accept-invitation", input)
            .await
            .0,
        400
    );
    assert_eq!(counts(&pool).await.2, 1);
}
