//! 利用者がダッシュボードを開く公開URL（Issue #1047）
//!
//! メールに載せるリンクは、この設定だけから組み立てる。要求の `Host` や転送ヘッダーは
//! 送り手が偽れるため使わない。

use crate::common::error::LbError;
use crate::db::management_events::{record, Target};
use reqwest::Url;
use serde_json::json;
use sqlx::SqlitePool;

/// `settings` テーブル上のキー
pub const KEY_PUBLIC_URL: &str = "public_url";

/// 公開URLを検証し、末尾の `/` を除いた形で返す
///
/// 拒否の理由には入力を含めない（利用者情報を誤って貼り付けた場合に残さないため）。
pub fn parse_public_url(input: &str) -> Result<String, &'static str> {
    let url = Url::parse(input.trim())
        .map_err(|_| "Public URL must be an absolute URL such as https://llmlb.example.com")?;
    let host = url.host_str().ok_or("Public URL must include a host")?;
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    if url.scheme() != "https" && !(url.scheme() == "http" && local) {
        return Err("Public URL must use https (http is accepted for localhost only)");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Public URL must not include a user name or password");
    }
    if url.query().is_some() || url.fragment().is_some() || url.path() != "/" {
        return Err("Public URL must not include a path, query or fragment");
    }
    Ok(url.as_str().trim_end_matches('/').to_string())
}

/// 保存されている公開URLを読む（未設定は `None`）
///
/// 検証を通らない値は、DB の直接編集などで入ったものとして未設定と同じに扱う。
pub async fn load_public_url(pool: &SqlitePool) -> Result<Option<String>, LbError> {
    let stored = crate::db::settings::SettingsStorage::new(pool.clone())
        .get_setting(KEY_PUBLIC_URL)
        .await?;
    Ok(stored.and_then(|value| parse_public_url(&value).ok()))
}

/// 検証済みの公開URLを、変更の監査と同時に保存する（`None` は未設定に戻す）
pub(crate) async fn save_public_url(
    pool: &SqlitePool,
    actor: &str,
    value: Option<&str>,
) -> Result<(), LbError> {
    let failed = |e: sqlx::Error| LbError::Database(format!("Failed to save public URL: {}", e));
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(failed)?;
    let current: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(KEY_PUBLIC_URL)
        .fetch_optional(&mut *tx)
        .await
        .map_err(failed)?;
    if current.as_deref() == value {
        return Ok(());
    }
    match value {
        Some(value) => {
            sqlx::query(
                "INSERT OR REPLACE INTO settings (key, value, updated_at)
                 VALUES (?, ?, datetime('now'))",
            )
            .bind(KEY_PUBLIC_URL)
            .bind(value)
            .execute(&mut *tx)
            .await
        }
        None => {
            sqlx::query("DELETE FROM settings WHERE key = ?")
                .bind(KEY_PUBLIC_URL)
                .execute(&mut *tx)
                .await
        }
    }
    .map_err(failed)?;
    record(
        &mut tx,
        actor,
        Target::Setting(KEY_PUBLIC_URL),
        "update",
        Some(json!({ "value": current })),
        json!({ "value": value }),
    )
    .await?;
    tx.commit().await.map_err(failed)
}
