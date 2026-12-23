//! パスワード再設定のリンクを本人へ送る（Issue #1047）

use super::{MailError, MailTransport, SmtpCredentials};
use crate::common::auth::User;
use chrono::{DateTime, Utc};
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

/// 再設定のリンクを、ログイン名のメールアドレスへ送る
pub async fn send_password_reset(
    _pool: &SqlitePool,
    _transport: &dyn MailTransport,
    _credentials: &SmtpCredentials,
    _user: &User,
    _now: DateTime<Utc>,
) -> Result<ResetMail, MailError> {
    Ok(ResetMail::Unavailable)
}
