//! Issue #1047: パスワード再設定のリンクを本人へメールで送る。

use crate::helpers::{
    build_app_with_admin, capture_logs, complete_settings, create_user_with_jwt,
    save_notification_settings, send_json, smtp_credentials, RecordingTransport,
};
use axum::http::{Method, StatusCode};
use axum::Router;
use chrono::{DateTime, Duration, Utc};
use llmlb::common::auth::{User, UserRole};
use llmlb::notifications::password_reset::{send_password_reset, ResetMail};
use llmlb::notifications::{Language, MailError, MailMessage, MailTransport, SmtpCredentials};
use serde_json::{json, Value};
use sqlx::SqlitePool;

const PUBLIC_URL: &str = "https://llmlb.example.com";
const SETTINGS: &str = "/api/dashboard/public-url";

struct World {
    app: Router,
    pool: SqlitePool,
    admin: String,
    transport: RecordingTransport,
}

impl World {
    /// 通知・SMTP・公開URLがそろった環境
    async fn ready() -> Self {
        let world = Self::without_public_url().await;
        let (status, _) = world.put_url(json!(PUBLIC_URL)).await;
        assert_eq!(status, StatusCode::OK);
        world
    }

    async fn without_public_url() -> Self {
        let (app, pool, admin) = build_app_with_admin().await;
        save_notification_settings(&pool, &complete_settings()).await;
        Self {
            app,
            pool,
            admin,
            transport: RecordingTransport::default(),
        }
    }

    async fn put_url(&self, value: Value) -> (StatusCode, Value) {
        send_json(
            &self.app,
            Method::PUT,
            SETTINGS,
            Some(&self.admin),
            Some(json!({ "public_url": value })),
        )
        .await
    }

    async fn settings(&self) -> Value {
        let (status, body) =
            send_json(&self.app, Method::GET, SETTINGS, Some(&self.admin), None).await;
        assert_eq!(status, StatusCode::OK);
        body
    }

    async fn user(&self, username: &str) -> User {
        create_user_with_jwt(&self.pool, username, UserRole::Viewer).await;
        self.find(username).await
    }

    async fn find(&self, username: &str) -> User {
        llmlb::db::users::find_by_username(&self.pool, username)
            .await
            .unwrap()
            .unwrap()
    }

    async fn request(&self, user: &User, now: DateTime<Utc>) -> ResetMail {
        send_password_reset(&self.pool, &self.transport, &smtp_credentials(), user, now)
            .await
            .unwrap()
    }

    /// 最後に届いたメールのリンクからトークンを取り出す
    fn token(&self) -> String {
        let sent = self.transport.sent();
        let body = &sent.last().expect("a mail was sent").body;
        let link = format!("{PUBLIC_URL}/dashboard/reset-password.html#token=");
        let start = body.find(&link).expect("link to the public URL") + link.len();
        body[start..].split_whitespace().next().unwrap().to_string()
    }

    async fn reset(&self, token: &str, password: &str) -> StatusCode {
        send_json(
            &self.app,
            Method::POST,
            "/api/auth/reset-password",
            None,
            Some(json!({ "token": token, "new_password": password })),
        )
        .await
        .0
    }

    async fn login(&self, username: &str, password: &str) -> StatusCode {
        send_json(
            &self.app,
            Method::POST,
            "/api/auth/login",
            None,
            Some(json!({ "username": username, "password": password })),
        )
        .await
        .0
    }

    async fn tokens(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM password_reset_tokens")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn link_goes_to_the_login_address_and_resets_the_password() {
    let w = World::ready().await;
    let user = w.user("alice@example.com").await;
    llmlb::db::users::set_email(&w.pool, user.id, Some("team@example.com"))
        .await
        .unwrap();
    let user = w.find("alice@example.com").await;

    for (language, subject, minutes) in [
        (Language::Ja, "パスワードの再設定", "30分"),
        (Language::En, "Password reset", "30 minutes"),
    ] {
        let mut settings = complete_settings();
        settings.language = language;
        save_notification_settings(&w.pool, &settings).await;
        let now = Utc::now() - Duration::minutes(if language == Language::Ja { 6 } else { 0 });
        assert_eq!(w.request(&user, now).await, ResetMail::Sent);
        let sent = w.transport.sent();
        let mail = sent.last().unwrap();
        assert_eq!(mail.to, ["alice@example.com"]);
        assert!(mail.subject.contains(subject), "{}", mail.subject);
        assert!(mail.body.contains(minutes), "{}", mail.body);
    }

    let token = w.token();
    assert_eq!(
        w.reset(&token, "Resetpass123").await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        w.login("alice@example.com", "Resetpass123").await,
        StatusCode::OK
    );
    assert_eq!(
        w.reset(&token, "Otherpass123").await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn only_the_latest_unexpired_link_works() {
    let w = World::ready().await;
    let user = w.user("alice@example.com").await;
    let now = Utc::now();

    assert_eq!(
        w.request(&user, now - Duration::minutes(31)).await,
        ResetMail::Sent
    );
    let expired = w.token();
    assert_eq!(
        w.reset(&expired, "Resetpass123").await,
        StatusCode::BAD_REQUEST
    );

    assert_eq!(
        w.request(&user, now - Duration::minutes(6)).await,
        ResetMail::Sent
    );
    let older = w.token();
    assert_eq!(w.request(&user, now).await, ResetMail::Sent);
    let latest = w.token();
    assert_eq!(
        w.reset(&older, "Resetpass123").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        w.reset(&latest, "Resetpass123").await,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn mails_are_limited_per_account_and_keep_the_last_link() {
    let w = World::ready().await;
    let user = w.user("alice@example.com").await;
    let other = w.user("bob@example.com").await;
    let now = Utc::now();

    for hours in [23, 20, 10, 5] {
        assert_eq!(
            w.request(&user, now - Duration::hours(hours)).await,
            ResetMail::Sent
        );
    }
    assert_eq!(
        w.request(&user, now - Duration::minutes(10)).await,
        ResetMail::Sent
    );
    let last = w.token();
    // 5分以内と、1日の6通目
    assert_eq!(
        w.request(&user, now - Duration::minutes(6)).await,
        ResetMail::Limited
    );
    assert_eq!(w.request(&user, now).await, ResetMail::Limited);
    assert_eq!(w.transport.sent().len(), 5);
    // 上限はアカウントごと
    assert_eq!(w.request(&other, now).await, ResetMail::Sent);
    assert_eq!(
        w.request(&other, now + Duration::minutes(4)).await,
        ResetMail::Limited
    );
    assert_eq!(
        w.request(&other, now + Duration::minutes(5)).await,
        ResetMail::Sent
    );
    // 上限を超えた申請は、届いたリンクを無効にしない
    assert_eq!(w.reset(&last, "Resetpass123").await, StatusCode::NO_CONTENT);
    // 24時間を過ぎた分は数えない
    assert_eq!(
        w.request(&user, now + Duration::hours(2)).await,
        ResetMail::Sent
    );
}

#[tokio::test]
async fn simultaneous_requests_send_one_mail() {
    let w = World::ready().await;
    let user = w.user("alice@example.com").await;
    let now = Utc::now();
    let (a, b, c) = tokio::join!(
        w.request(&user, now),
        w.request(&user, now),
        w.request(&user, now)
    );
    let sent = [a, b, c].iter().filter(|r| **r == ResetMail::Sent).count();
    assert_eq!(sent, 1);
    assert_eq!(w.transport.sent().len(), 1);
}

#[tokio::test]
async fn accounts_without_a_deliverable_login_are_left_to_the_administrator() {
    let w = World::ready().await;
    let admin = w.find("notify-admin").await;
    llmlb::db::users::set_email(&w.pool, admin.id, Some("ops@example.com"))
        .await
        .unwrap();
    let admin = w.find("notify-admin").await;
    assert_eq!(w.request(&admin, Utc::now()).await, ResetMail::NotEligible);

    let mut disabled = w.user("gone@example.com").await;
    disabled.disabled = true;
    assert_eq!(
        w.request(&disabled, Utc::now()).await,
        ResetMail::NotEligible
    );
    let mut service = w.user("robot@example.com").await;
    service.service = true;
    assert_eq!(
        w.request(&service, Utc::now()).await,
        ResetMail::NotEligible
    );

    assert!(w.transport.sent().is_empty());
    assert_eq!(w.tokens().await, 0);
}

#[tokio::test]
async fn nothing_is_issued_until_mail_and_public_url_are_ready() {
    let w = World::without_public_url().await;
    let user = w.user("alice@example.com").await;
    assert_eq!(w.request(&user, Utc::now()).await, ResetMail::Unavailable);

    w.put_url(json!(PUBLIC_URL)).await;
    let mut settings = complete_settings();
    settings.enabled = false;
    save_notification_settings(&w.pool, &settings).await;
    assert_eq!(w.request(&user, Utc::now()).await, ResetMail::Unavailable);

    save_notification_settings(&w.pool, &complete_settings()).await;
    let result = send_password_reset(
        &w.pool,
        &w.transport,
        &SmtpCredentials::default(),
        &user,
        Utc::now(),
    )
    .await
    .unwrap();
    assert_eq!(result, ResetMail::Unavailable);
    assert!(w.transport.sent().is_empty());
    assert_eq!(w.tokens().await, 0);
}

#[tokio::test]
async fn delivery_failure_is_shown_to_administrators_without_the_link() {
    let w = World::ready().await;
    let user = w.user("alice@example.com").await;
    let logs = capture_logs();
    w.transport.fail_next(1);
    send_password_reset(
        &w.pool,
        &w.transport,
        &smtp_credentials(),
        &user,
        Utc::now() - Duration::minutes(6),
    )
    .await
    .unwrap_err();
    let error = w.settings().await["last_error"].to_string();
    assert!(error.contains("simulated SMTP outage"), "{error}");
    assert!(!error.contains("reset-password.html"), "{error}");

    assert_eq!(w.request(&user, Utc::now()).await, ResetMail::Sent);
    assert_eq!(w.settings().await["last_error"], Value::Null);

    let token = w.token();
    let logs = logs.contents();
    assert!(!logs.contains(&token), "{logs}");
    assert!(!logs.contains("reset-password.html"), "{logs}");
    let audit: String =
        sqlx::query_scalar("SELECT COALESCE(group_concat(after_json),'') FROM management_events")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert!(!audit.contains(&token), "{audit}");
}

#[tokio::test]
async fn changing_the_login_or_password_revokes_the_link() {
    for change in [
        json!({ "username": "alice2@example.com" }),
        json!({ "password": "Adminset123" }),
    ] {
        let w = World::ready().await;
        let user = w.user("alice@example.com").await;
        assert_eq!(w.request(&user, Utc::now()).await, ResetMail::Sent);
        let path = format!("/api/users/{}", user.id);
        let (status, _) = send_json(
            &w.app,
            Method::PUT,
            &path,
            Some(&w.admin),
            Some(change.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            w.reset(&w.token(), "Resetpass123").await,
            StatusCode::BAD_REQUEST,
            "{change}"
        );
    }
}

#[tokio::test]
async fn the_answer_is_the_same_for_every_account_and_configuration() {
    let w = World::without_public_url().await;
    w.user("alice@example.com").await;
    let mut answers = Vec::new();
    for ready in [false, true] {
        if ready {
            w.put_url(json!(PUBLIC_URL)).await;
        }
        for email in ["alice@example.com", "nobody@example.com", "notify-admin"] {
            answers.push(
                send_json(
                    &w.app,
                    Method::POST,
                    "/api/auth/forgot-password",
                    None,
                    Some(json!({ "email": email })),
                )
                .await,
            );
        }
    }
    assert_eq!(answers[0].0, StatusCode::ACCEPTED);
    assert!(
        answers.iter().all(|answer| *answer == answers[0]),
        "{answers:?}"
    );
}

#[tokio::test]
async fn public_url_is_validated_and_normalised() {
    let w = World::without_public_url().await;
    let initial = w.settings().await;
    assert_eq!(initial["public_url"], Value::Null);
    assert_eq!(initial["password_reset"]["state"], "unavailable");
    assert_eq!(initial["password_reset"]["reason"], "Public URL is not set");

    for (value, stored) in [
        ("https://llmlb.example.com", "https://llmlb.example.com"),
        (" https://LLMLB.example.com/ ", "https://llmlb.example.com"),
        (
            "https://llmlb.example.com:8443/",
            "https://llmlb.example.com:8443",
        ),
        ("http://localhost:32768", "http://localhost:32768"),
        ("http://127.0.0.1:32768", "http://127.0.0.1:32768"),
        ("http://[::1]:32768", "http://[::1]:32768"),
    ] {
        let (status, body) = w.put_url(json!(value)).await;
        assert_eq!(status, StatusCode::OK, "{value}: {body}");
        assert_eq!(body["public_url"], stored);
    }
    for value in [
        "http://llmlb.example.com",
        "http://localhost.example.com",
        "ftp://llmlb.example.com",
        "javascript:alert(1)",
        "llmlb.example.com",
        "https://user:secret@llmlb.example.com",
        "https://user@llmlb.example.com",
        "https://llmlb.example.com/?a=1",
        "https://llmlb.example.com/#a",
        "https://llmlb.example.com/base",
        "https://",
    ] {
        let (status, body) = w.put_url(json!(value)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{value}");
        assert!(!body.to_string().contains("secret"), "{body}");
    }
    assert_eq!(w.settings().await["public_url"], "http://[::1]:32768");
    let (status, body) = w.put_url(Value::Null).await;
    assert_eq!(
        (status, &body["public_url"]),
        (StatusCode::OK, &Value::Null)
    );
}

#[tokio::test]
async fn only_administrators_manage_the_public_url_and_changes_are_audited() {
    let w = World::without_public_url().await;
    let viewer = create_user_with_jwt(&w.pool, "viewer@example.com", UserRole::Viewer).await;
    let body = json!({ "public_url": PUBLIC_URL });
    for (method, body) in [(Method::GET, None), (Method::PUT, Some(body.clone()))] {
        let (status, _) = send_json(
            &w.app,
            method.clone(),
            SETTINGS,
            Some(&viewer),
            body.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = send_json(&w.app, method, SETTINGS, None, body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // 汎用の設定 API からは読み書きできない
    let path = "/api/dashboard/settings/public_url";
    for (method, body) in [
        (Method::GET, None),
        (Method::PUT, Some(json!({ "value": "x" }))),
    ] {
        let (status, _) = send_json(&w.app, method, path, Some(&w.admin), body).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    // 同じ値の保存は変更ではない
    for value in [json!(PUBLIC_URL), json!(PUBLIC_URL), Value::Null] {
        assert_eq!(w.put_url(value).await.0, StatusCode::OK);
    }
    let admin = w.find("notify-admin").await.id.to_string();
    let events: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT actor_id,target_id,action,before_json,after_json FROM management_events
         WHERE target_type='setting' ORDER BY id",
    )
    .fetch_all(&w.pool)
    .await
    .unwrap();
    let set = json!({ "value": PUBLIC_URL }).to_string();
    let unset = json!({ "value": null }).to_string();
    let event = |before: &str, after: &str| {
        (
            admin.clone(),
            "public_url".to_string(),
            "update".to_string(),
            before.to_string(),
            after.to_string(),
        )
    };
    assert_eq!(events, [event(&unset, &set), event(&set, &unset)]);
}

#[tokio::test]
async fn the_change_is_not_saved_without_its_audit_record() {
    let w = World::without_public_url().await;
    sqlx::query(
        "CREATE TRIGGER fail BEFORE INSERT ON management_events
         BEGIN SELECT RAISE(ABORT,'audit unavailable'); END",
    )
    .execute(&w.pool)
    .await
    .unwrap();
    assert_eq!(
        w.put_url(json!(PUBLIC_URL)).await.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(w.settings().await["public_url"], Value::Null);
}

/// 監査の表を作り直す移行で、既存の記録と追記専用の制約が残る
#[tokio::test]
async fn migration_keeps_audit_records_and_their_protection() {
    // メモリ上の DB は接続ごとに別になるため、接続を1つに限る
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let mut migrator = sqlx::migrate!("./migrations");
    let all = migrator.migrations.to_vec();
    let last = all
        .iter()
        .position(|m| m.description == "audit setting changes")
        .unwrap();
    migrator.migrations = all[..last].to_vec().into();
    migrator.run(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO management_events VALUES(7,'2026-12-23','a','user','u',NULL,'role',NULL,'{}')",
    )
    .execute(&pool)
    .await
    .unwrap();

    migrator.migrations = all.into();
    migrator.run(&pool).await.unwrap();
    let kept: (i64, String, String) =
        sqlx::query_as("SELECT id,actor_id,action FROM management_events")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, (7, "a".into(), "role".into()));
    for change in [
        "DELETE FROM management_events",
        "UPDATE management_events SET actor_id='b'",
    ] {
        assert!(
            sqlx::query(change).execute(&pool).await.is_err(),
            "{change}"
        );
    }
}

/// 拒否の応答に、送った本文をエンコードして引用するメールサーバー
struct QuotingServer;

#[async_trait::async_trait]
impl MailTransport for QuotingServer {
    async fn send(&self, message: &MailMessage) -> Result<(), MailError> {
        let quoted: String = message.body.bytes().map(|b| format!("{b:02x}")).collect();
        Err(MailError::Server {
            code: Some(554),
            message: format!("permanent error (554): rejected: {quoted}"),
        })
    }
}

#[tokio::test]
async fn a_quoted_mail_body_is_not_recorded() {
    let w = World::ready().await;
    let user = w.user("alice@example.com").await;
    let error = send_password_reset(
        &w.pool,
        &QuotingServer,
        &smtp_credentials(),
        &user,
        Utc::now(),
    )
    .await
    .unwrap_err()
    .to_string();
    let shown = w.settings().await["last_error"].to_string();
    for text in [error, shown] {
        assert!(text.contains("554"), "{text}");
        assert!(!text.contains("rejected"), "{text}");
    }
}

/// 申請を受けてから発行するまでの間に、アカウントが変わった場合
#[tokio::test]
async fn an_account_changed_during_the_request_gets_no_link() {
    for change in [
        "UPDATE users SET username='alice2@example.com' WHERE id=?",
        "UPDATE users SET disabled_at='2026-12-24T00:00:00Z' WHERE id=?",
    ] {
        let w = World::ready().await;
        let before = w.user("alice@example.com").await;
        sqlx::query(change)
            .bind(before.id.to_string())
            .execute(&w.pool)
            .await
            .unwrap();
        assert_eq!(
            w.request(&before, Utc::now()).await,
            ResetMail::NotEligible,
            "{change}"
        );
        assert!(w.transport.sent().is_empty());
        assert_eq!(w.tokens().await, 0);
    }
}

/// 専用 API ができる前に、汎用の設定 API で保存できた値
#[tokio::test]
async fn an_unverified_stored_url_is_not_used() {
    let w = World::without_public_url().await;
    let user = w.user("alice@example.com").await;
    llmlb::db::settings::SettingsStorage::new(w.pool.clone())
        .set_setting("public_url", "http://other.example.com/page")
        .await
        .unwrap();
    assert_eq!(w.settings().await["public_url"], Value::Null);
    assert_eq!(w.request(&user, Utc::now()).await, ResetMail::Unavailable);
    assert!(w.transport.sent().is_empty());
}
