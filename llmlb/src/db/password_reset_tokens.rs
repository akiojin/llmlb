//! パスワードリセットトークン（SPEC #580 US-008）
//!
//! 本人へのメールのために発行し、reset-password で一度だけ消費する。
//! DB には平文を保存せず SHA-256 ハッシュのみを保持する。

use crate::common::error::LbError;
use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::{SqliteConnection, SqlitePool};
use uuid::Uuid;

/// 平文トークンの長さ（英数字62種 × 48文字 ≒ 285bit のエントロピー）
const TOKEN_LENGTH: usize = 48;

/// トークンの有効期間（分）
pub const TTL_MINUTES: i64 = 30;
/// 同じアカウントへ続けて発行できる間隔（分）
const MIN_INTERVAL_MINUTES: i64 = 5;
/// 同じアカウントへ24時間に発行できる数
const MAX_PER_DAY: i64 = 5;

fn hash_token(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// 発行の結果
#[derive(Debug, PartialEq, Eq)]
pub enum Issued {
    /// 発行した平文トークン
    Token(String),
    /// 上限（5分に1つ、24時間に5つ）に達している。発行済みのトークンは変えない
    Limited,
    /// `username` でサインインできるアカウントではなくなっている
    AccountChanged,
}

/// `username` のアカウントのリセットトークンを発行する
///
/// 宛先を決めた後にログイン名の変更や停止が確定していることがあるため、発行と同じ
/// トランザクションで確かめ直す。
/// 発行すると以前のトークンは失効するため、有効なトークンは常に最新の1つだけ。
/// 上限を数えるため、行は24時間残す。
pub async fn issue(
    pool: &SqlitePool,
    user_id: Uuid,
    username: &str,
    now: DateTime<Utc>,
) -> Result<Issued, LbError> {
    let failed = |e: sqlx::Error| LbError::Database(format!("Failed to issue reset token: {}", e));
    let user_id = user_id.to_string();
    let day_ago = (now - Duration::days(1)).timestamp_millis();
    let recent = (now - Duration::minutes(MIN_INTERVAL_MINUTES)).timestamp_millis();
    let expires_at = (now + Duration::minutes(TTL_MINUTES)).timestamp_millis();
    let now = now.timestamp_millis();

    // 数えてから書くまでの間に、同時の申請を割り込ませない
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(failed)?;
    let unchanged: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users
         WHERE id = ? AND username = ? AND service = 0 AND disabled_at IS NULL)",
    )
    .bind(&user_id)
    .bind(username)
    .fetch_one(&mut *tx)
    .await
    .map_err(failed)?;
    if !unchanged {
        return Ok(Issued::AccountChanged);
    }
    let (issued, just_issued): (i64, bool) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(MAX(created_at), 0) > ?
         FROM password_reset_tokens WHERE user_id = ? AND created_at > ?",
    )
    .bind(recent)
    .bind(&user_id)
    .bind(day_ago)
    .fetch_one(&mut *tx)
    .await
    .map_err(failed)?;
    if just_issued || issued >= MAX_PER_DAY {
        return Ok(Issued::Limited);
    }

    sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = ? AND created_at <= ?")
        .bind(&user_id)
        .bind(day_ago)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    revoke(&mut tx, &user_id).await?;
    let token = crate::auth::generate_random_token(TOKEN_LENGTH);
    sqlx::query(
        "INSERT INTO password_reset_tokens (id, user_id, token_hash, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&user_id)
    .bind(hash_token(&token))
    .bind(now)
    .bind(expires_at)
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;

    Ok(Issued::Token(token))
}

/// ユーザーの未使用のトークンを失効させる（発行数の上限には数え続ける）
pub(crate) async fn revoke(db: &mut SqliteConnection, user_id: &str) -> Result<(), LbError> {
    sqlx::query(
        "UPDATE password_reset_tokens SET expires_at = 0 WHERE user_id = ? AND used_at IS NULL",
    )
    .bind(user_id)
    .execute(db)
    .await
    .map_err(|e| LbError::Database(format!("Failed to revoke reset tokens: {}", e)))?;
    Ok(())
}

/// 有効なトークンを原子的に消費し、対象ユーザーIDを返す
///
/// 不明・期限切れ・使用済みのトークンは `Ok(None)`。
pub async fn consume(pool: &SqlitePool, token: &str) -> Result<Option<Uuid>, LbError> {
    let now = Utc::now().timestamp_millis();
    let user_id: Option<String> = sqlx::query_scalar(
        "UPDATE password_reset_tokens SET used_at = ?
         WHERE token_hash = ? AND used_at IS NULL AND expires_at > ?
           AND user_id IN (SELECT id FROM users WHERE service = 0 AND disabled_at IS NULL)
         RETURNING user_id",
    )
    .bind(now)
    .bind(hash_token(token))
    .bind(now)
    .fetch_optional(pool)
    .await
    .map_err(|e| LbError::Database(format!("Failed to consume reset token: {}", e)))?;

    user_id
        .map(|id| {
            Uuid::parse_str(&id)
                .map_err(|e| LbError::Database(format!("Invalid user id in reset token: {}", e)))
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::auth::UserRole;
    use crate::db::users;

    async fn setup() -> (SqlitePool, Uuid) {
        let pool = crate::db::test_utils::test_db_pool().await;
        let user = users::create(&pool, "alice@example.com", "hash", UserRole::Viewer, false)
            .await
            .unwrap();
        (pool, user.id)
    }

    async fn issued(pool: &SqlitePool, user_id: Uuid, ago: Duration) -> String {
        match issue(pool, user_id, "alice@example.com", Utc::now() - ago).await {
            Ok(Issued::Token(token)) => token,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn issued_token_is_consumed_once() {
        let (pool, user_id) = setup().await;
        let token = issued(&pool, user_id, Duration::zero()).await;
        assert_eq!(token.len(), TOKEN_LENGTH);

        assert_eq!(consume(&pool, &token).await.unwrap(), Some(user_id));
        assert_eq!(consume(&pool, &token).await.unwrap(), None);
    }

    #[tokio::test]
    async fn plaintext_token_is_not_stored() {
        let (pool, user_id) = setup().await;
        let token = issued(&pool, user_id, Duration::zero()).await;

        let stored: String = sqlx::query_scalar("SELECT token_hash FROM password_reset_tokens")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_ne!(stored, token);
        assert_eq!(stored, hash_token(&token));
    }

    #[tokio::test]
    async fn expired_token_is_rejected() {
        let (pool, user_id) = setup().await;
        let token = issued(&pool, user_id, Duration::minutes(31)).await;

        assert_eq!(consume(&pool, &token).await.unwrap(), None);
    }

    #[tokio::test]
    async fn unknown_token_is_rejected() {
        let (pool, _user_id) = setup().await;

        assert_eq!(consume(&pool, "unknown").await.unwrap(), None);
    }

    #[tokio::test]
    async fn reissue_revokes_previous_unused_token() {
        let (pool, user_id) = setup().await;
        let first = issued(&pool, user_id, Duration::minutes(6)).await;
        let second = issued(&pool, user_id, Duration::zero()).await;

        assert_eq!(consume(&pool, &first).await.unwrap(), None);
        assert_eq!(consume(&pool, &second).await.unwrap(), Some(user_id));
    }

    #[tokio::test]
    async fn tokens_are_removed_with_user() {
        let (pool, user_id) = setup().await;
        let token = issued(&pool, user_id, Duration::zero()).await;
        users::delete(&pool, user_id).await.unwrap();

        assert_eq!(consume(&pool, &token).await.unwrap(), None);
    }
}
