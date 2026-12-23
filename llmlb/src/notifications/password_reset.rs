//! パスワード再設定のリンクを本人へ送る（Issue #1047）

use super::config::{smtp_config, KEY_ENABLED, KEY_PASSWORD_RESET_LAST_ERROR};
use super::public_url::load_public_url;
use super::{
    load_settings, parse_address, Language, LoadedSettings, MailError, MailMessage, MailTransport,
    NotificationStatus, SmtpCredentials, SmtpMailTransport,
};
use crate::common::auth::User;
use crate::common::error::LbError;
use crate::db::password_reset_tokens::{issue, Issued, TTL_MINUTES};
use crate::db::settings::SettingsStorage;
use chrono::{DateTime, Local, Utc};
use sqlx::SqlitePool;

/// 申請に対して行ったこと
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMail {
    /// リンクを送った
    Sent,
    /// メールまたは公開URLの設定がそろっていない
    Unavailable,
    /// メールの対象外のアカウント。管理者がパスワードを設定する
    NotEligible,
    /// 送信の上限に達している
    Limited,
}

/// リンクを送れる状態か。送れない場合は理由を返す
///
/// 日次ダイジェストの宛先と時刻の設定には左右されない。
pub fn password_reset_status(
    loaded: &LoadedSettings,
    credentials: &SmtpCredentials,
    public_url: Option<&str>,
) -> NotificationStatus {
    if public_url.is_none() {
        return NotificationStatus::unavailable("Public URL is not set".to_string());
    }
    if let Some(invalid) = loaded.invalid.iter().find(|item| item.key == KEY_ENABLED) {
        return NotificationStatus::unavailable(super::config::invalid_reason(invalid));
    }
    if !loaded.settings.enabled {
        return NotificationStatus::disabled();
    }
    if let Err(reason) = smtp_config(loaded, credentials) {
        return NotificationStatus::unavailable(reason);
    }
    NotificationStatus::active()
}

/// 再設定のリンクを、ログイン名のメールアドレスへ送る
///
/// 通知先メール（`users.email`）は管理者が変更できるため使わない。
pub async fn send_password_reset(
    pool: &SqlitePool,
    transport: &dyn MailTransport,
    credentials: &SmtpCredentials,
    user: &User,
    now: DateTime<Utc>,
) -> Result<ResetMail, MailError> {
    let failed = |error: LbError| MailError::NotConfigured(error.to_string());
    if !user.can_sign_in() {
        return Ok(ResetMail::NotEligible);
    }
    let Ok(address) = parse_address(&user.username) else {
        return Ok(ResetMail::NotEligible);
    };
    let storage = SettingsStorage::new(pool.clone());
    let loaded = load_settings(&storage).await.map_err(failed)?;
    let public_url = load_public_url(pool).await.map_err(failed)?;
    let status = password_reset_status(&loaded, credentials, public_url.as_deref());
    let (Some(public_url), None) = (public_url, status.reason) else {
        return Ok(ResetMail::Unavailable);
    };
    let issued = issue(pool, user.id, &user.username, now)
        .await
        .map_err(failed)?;
    let token = match issued {
        Issued::Token(token) => token,
        Issued::Limited => return Ok(ResetMail::Limited),
        Issued::AccountChanged => return Ok(ResetMail::NotEligible),
    };

    let link = format!("{public_url}/dashboard/reset-password.html#token={token}");
    let sent = transport
        .send(&render(loaded.settings.language, address, &link))
        .await;
    // メールサーバーの応答文は本文（リンク）を引用している場合があるため、応答コードだけを残す
    let last_error = match &sent {
        Ok(()) => String::new(),
        Err(error) => {
            let reason = match error {
                MailError::Server {
                    code: Some(code), ..
                } => format!("mail server answered {code}"),
                MailError::Server { code: None, .. } => {
                    "mail server gave an unreadable answer".to_string()
                }
                other => other.to_string(),
            };
            let at = now.with_timezone(&Local).format("%Y-%m-%d %H:%M");
            format!("{at} {reason}")
        }
    };
    storage
        .set_setting(KEY_PASSWORD_RESET_LAST_ERROR, &last_error)
        .await
        .map_err(failed)?;
    match sent {
        Ok(()) => Ok(ResetMail::Sent),
        Err(_) => Err(MailError::Delivery(last_error)),
    }
}

fn render(language: Language, to: String, link: &str) -> MailMessage {
    let (subject, body) = match language {
        Language::Ja => (
            "[llmlb] パスワードの再設定",
            format!("パスワードの再設定の申請を受け付けました。\n\n次のリンクを開いて、新しいパスワードを設定してください。\n{link}\n\nリンクは{TTL_MINUTES}分間有効で、1回だけ使えます。\n心当たりがない場合は、このメールを無視してください。パスワードは変わりません。\n"),
        ),
        Language::En => (
            "[llmlb] Password reset",
            format!("A password reset was requested for your account.\n\nOpen this link to set a new password:\n{link}\n\nThe link is valid for {TTL_MINUTES} minutes and works once.\nIf you did not request this, ignore this mail. Your password stays the same.\n"),
        ),
    };
    MailMessage {
        to: vec![to],
        subject: subject.to_string(),
        body,
    }
}

/// 申請の応答とは別に配送を始める。設定・送信の成否は応答に影響しない。
pub fn start_password_reset(pool: SqlitePool, user: User) {
    tokio::spawn(async move {
        let credentials = SmtpCredentials::from_env();
        let transport = SmtpMailTransport::new(pool.clone(), credentials.clone());
        match send_password_reset(&pool, &transport, &credentials, &user, Utc::now()).await {
            Ok(result) => tracing::info!(user_id = %user.id, ?result, "Password reset mail"),
            Err(error) => {
                tracing::warn!(user_id = %user.id, %error, "Failed to send password reset mail")
            }
        }
    });
}
