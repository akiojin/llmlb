//! 設定テーブルのストレージ層
//!
//! SQLiteベースのキーバリュー設定を永続化

use crate::common::error::{LbError, RouterResult};
use crate::db::management_events::{record, Target};
use serde_json::json;
use sqlx::SqlitePool;
use std::collections::HashMap;

/// 設定ストレージ
#[derive(Clone)]
pub struct SettingsStorage {
    pool: SqlitePool,
}

impl SettingsStorage {
    /// 新しいストレージインスタンスを作成
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// 設定値を取得
    pub async fn get_setting(&self, key: &str) -> RouterResult<Option<String>> {
        let result = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| LbError::Database(format!("Failed to get setting: {}", e)))?;

        Ok(result)
    }

    /// 設定値を保存（INSERT OR REPLACE）
    pub async fn set_setting(&self, key: &str, value: &str) -> RouterResult<()> {
        sqlx::query(
            "INSERT OR REPLACE INTO settings (key, value, updated_at) VALUES (?, ?, datetime('now'))",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await
        .map_err(|e| LbError::Database(format!("Failed to set setting: {}", e)))?;

        Ok(())
    }

    /// 設定値を、変更の監査と同時に保存する（`None` は未設定に戻す）
    ///
    /// 保存済みの値と同じなら何もしない。`default` は、未設定のときの変更前の値として監査に残す。
    pub(crate) async fn set_audited(
        &self,
        actor: &str,
        key: &str,
        default: Option<&str>,
        value: Option<&str>,
    ) -> RouterResult<()> {
        let failed = |e: sqlx::Error| LbError::Database(format!("Failed to save {key}: {e}"));
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failed)?;
        let current: Option<String> =
            sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
                .bind(key)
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
                .bind(key)
                .bind(value)
                .execute(&mut *tx)
                .await
            }
            None => {
                sqlx::query("DELETE FROM settings WHERE key = ?")
                    .bind(key)
                    .execute(&mut *tx)
                    .await
            }
        }
        .map_err(failed)?;
        record(
            &mut tx,
            actor,
            Target::Setting(key),
            "update",
            Some(json!({ "value": current.as_deref().or(default) })),
            json!({ "value": value }),
        )
        .await?;
        tx.commit().await.map_err(failed)
    }

    /// 指定した接頭辞で始まるキーの設定値をまとめて取得
    pub async fn get_settings_with_prefix(
        &self,
        prefix: &str,
    ) -> RouterResult<HashMap<String, String>> {
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT key, value FROM settings WHERE substr(key, 1, length(?)) = ?")
                .bind(prefix)
                .bind(prefix)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| LbError::Database(format!("Failed to get settings: {}", e)))?;

        Ok(rows.into_iter().collect())
    }

    /// 複数の設定値を 1 トランザクションで保存（全件成功するか、何も変更しない）
    pub async fn set_settings(&self, entries: &[(&str, &str)]) -> RouterResult<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| LbError::Database(format!("Failed to begin transaction: {}", e)))?;

        for (key, value) in entries {
            sqlx::query(
                "INSERT OR REPLACE INTO settings (key, value, updated_at) VALUES (?, ?, datetime('now'))",
            )
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await
            .map_err(|e| LbError::Database(format!("Failed to set setting: {}", e)))?;
        }

        tx.commit()
            .await
            .map_err(|e| LbError::Database(format!("Failed to commit settings: {}", e)))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_utils::TEST_LOCK;

    async fn setup() -> SettingsStorage {
        let pool = crate::db::test_utils::test_db_pool().await;
        SettingsStorage::new(pool)
    }

    #[tokio::test]
    async fn get_nonexistent_key_returns_none() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        let result = storage.get_setting("nonexistent").await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn set_and_get_roundtrip() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage.set_setting("theme", "dark").await.unwrap();
        let result = storage.get_setting("theme").await.unwrap();
        assert_eq!(result, Some("dark".to_string()));
    }

    #[tokio::test]
    async fn set_overwrites_existing_value() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage.set_setting("lang", "en").await.unwrap();
        storage.set_setting("lang", "ja").await.unwrap();
        let result = storage.get_setting("lang").await.unwrap();
        assert_eq!(result, Some("ja".to_string()));
    }

    #[tokio::test]
    async fn multiple_keys_are_independent() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage.set_setting("key_a", "value_a").await.unwrap();
        storage.set_setting("key_b", "value_b").await.unwrap();
        assert_eq!(
            storage.get_setting("key_a").await.unwrap(),
            Some("value_a".to_string())
        );
        assert_eq!(
            storage.get_setting("key_b").await.unwrap(),
            Some("value_b".to_string())
        );
    }

    #[tokio::test]
    async fn set_empty_string_value() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage.set_setting("empty", "").await.unwrap();
        let result = storage.get_setting("empty").await.unwrap();
        assert_eq!(result, Some(String::new()));
    }

    #[tokio::test]
    async fn set_and_get_unicode_value() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage
            .set_setting("greeting", "こんにちは世界")
            .await
            .unwrap();
        let result = storage.get_setting("greeting").await.unwrap();
        assert_eq!(result, Some("こんにちは世界".to_string()));
    }

    #[tokio::test]
    async fn set_long_value() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        let long_val = "x".repeat(10_000);
        storage.set_setting("long", &long_val).await.unwrap();
        let result = storage.get_setting("long").await.unwrap();
        assert_eq!(result, Some(long_val));
    }

    #[tokio::test]
    async fn set_json_value() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        let json_val = r#"{"key": "value", "number": 42}"#;
        storage.set_setting("config", json_val).await.unwrap();
        let result = storage.get_setting("config").await.unwrap();
        assert_eq!(result, Some(json_val.to_string()));
    }

    #[tokio::test]
    async fn set_special_characters_key() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage
            .set_setting("key.with.dots", "dotted")
            .await
            .unwrap();
        storage
            .set_setting("key-with-dashes", "dashed")
            .await
            .unwrap();
        assert_eq!(
            storage.get_setting("key.with.dots").await.unwrap(),
            Some("dotted".to_string())
        );
        assert_eq!(
            storage.get_setting("key-with-dashes").await.unwrap(),
            Some("dashed".to_string())
        );
    }

    #[tokio::test]
    async fn get_settings_with_prefix_returns_only_matching_keys() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage.set_setting("mail.host", "smtp").await.unwrap();
        storage.set_setting("mail.port", "587").await.unwrap();
        storage.set_setting("mailbox", "other").await.unwrap();
        storage.set_setting("mai_x", "wildcard").await.unwrap();

        let found = storage.get_settings_with_prefix("mail.").await.unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found.get("mail.host").map(String::as_str), Some("smtp"));
        assert_eq!(found.get("mail.port").map(String::as_str), Some("587"));

        // 接頭辞は LIKE のワイルドカードとして解釈されない
        let literal = storage.get_settings_with_prefix("mai_").await.unwrap();
        assert_eq!(literal.len(), 1);
        assert!(literal.contains_key("mai_x"));

        assert!(storage
            .get_settings_with_prefix("absent.")
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn set_settings_writes_and_overwrites_all_entries() {
        let _lock = TEST_LOCK.lock().await;
        let storage = setup().await;
        storage.set_setting("batch.a", "old").await.unwrap();

        storage
            .set_settings(&[("batch.a", "new"), ("batch.b", "created")])
            .await
            .unwrap();

        assert_eq!(
            storage.get_setting("batch.a").await.unwrap().as_deref(),
            Some("new")
        );
        assert_eq!(
            storage.get_setting("batch.b").await.unwrap().as_deref(),
            Some("created")
        );
    }
}
