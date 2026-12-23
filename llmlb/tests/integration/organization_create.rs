#[path = "../support/organization.rs"]
mod helpers;
use helpers::*;
use llmlb::common::auth::UserRole;
use serde_json::{json, Value};
use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};

#[tokio::test]
async fn rollback_on_invalid_membership_audit_or_revocation() {
    let (app, pool) = crate::support::lb::create_test_lb().await;
    let (id, token) = identity(&pool, "admin", UserRole::Admin).await;
    identity(&pool, "other", UserRole::Admin).await;
    for admins in [
        json!([]),
        json!([{"user_id":id},{"user_id":id}]),
        json!([{"username":"new@example.org"},{"user_id":uuid::Uuid::new_v4()}]),
    ] {
        assert_eq!(
            call(
                &app,
                &token,
                "POST",
                PATH,
                json!({"name":"X","administrators":admins})
            )
            .await
            .0,
            400
        );
        assert_eq!(counts(&pool).await, (0, 0, 2, 0));
    }
    let input = json!({"name":"X","administrators":[{"username":"new@example.org"}]});
    for (trigger,status) in [
 ("BEFORE INSERT ON organization_events BEGIN SELECT RAISE(ABORT,'audit unavailable'); END",500),
 ("AFTER INSERT ON organization_events BEGIN UPDATE users SET role='viewer' WHERE id=NEW.actor_id; END",403)] {
 sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TRIGGER inject {trigger}"))).execute(&pool).await.unwrap();
 assert_eq!(call(&app,&token,"POST",PATH,input.clone()).await.0,status);
 assert_eq!(counts(&pool).await,(0,0,2,0));
 sqlx::query("DROP TRIGGER inject").execute(&pool).await.unwrap();
 }
    sqlx::query("DROP TABLE organizations")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(call(&app, &token, "GET", PATH, Value::Null).await.0, 500);
}

#[tokio::test]
async fn race_then_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let opts = SqliteConnectOptions::new()
        .filename(dir.path().join("test.db"))
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(opts.clone()).await.unwrap();
    let mut old = sqlx::migrate!("./migrations");
    old.migrations
        .to_mut()
        .retain(|m| m.version < 20261222000001);
    old.run(&pool).await.unwrap();
    let (id, token) = identity(&pool, "admin", UserRole::Admin).await;
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    let app = crate::support::lb::build_test_router(pool.clone()).await;
    let a = json!({"name":"東京　支店","administrators":[{"username":"one@example.org"}]});
    let b = json!({"name":"東京 支店","administrators":[{"username":"two@example.org"}]});
    let (first, second) = tokio::join!(
        call(&app, &token, "POST", PATH, a),
        call(&app, &token, "POST", PATH, b)
    );
    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [201, 409]);
    assert_eq!(counts(&pool).await, (1, 1, 2, 1));
    let created = if first.0 == 201 { first.1 } else { second.1 };
    let path = format!("{PATH}/{}", created["organization"]["id"].as_str().unwrap());
    drop(app);
    pool.close().await;
    let pool = SqlitePool::connect_with(opts).await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    let app = crate::support::lb::build_test_router(pool.clone()).await;
    let (status, detail) = call(&app, &token, "GET", &path, Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(detail["organization"], created["organization"]);
    assert_eq!(detail["administrator_ids"], created["administrator_ids"]);
    sqlx::query("UPDATE organizations SET state='archived'")
        .execute(&pool)
        .await
        .unwrap();
    let again = json!({"name":"東京 支店","administrators":[{"user_id":id}]});
    assert_eq!(call(&app, &token, "POST", PATH, again).await.0, 409);
    assert_eq!(counts(&pool).await, (1, 1, 2, 1));
    pool.close().await;
}
