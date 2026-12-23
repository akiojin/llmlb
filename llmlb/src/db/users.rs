// T050-T052: ユーザーCRUD操作

use super::api_keys::{revoke, Scope};
use super::management_events::{record, Target};
use crate::common::auth::{User, UserRole};
use crate::common::error::{CommonError, LbError};
use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use uuid::Uuid;

/// ユーザーを作成
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `username` - ユーザー名
/// * `password_hash` - bcryptハッシュ化されたパスワード
/// * `role` - ユーザーロール
///
/// # Returns
/// * `Ok(User)` - 作成されたユーザー
/// * `Err(LbError)` - 作成失敗（ユーザー名重複など）
pub async fn create(
    pool: &SqlitePool,
    username: &str,
    password_hash: &str,
    role: UserRole,
    must_change_password: bool,
) -> Result<User, LbError> {
    create_with_id(
        pool,
        Uuid::new_v4(),
        username,
        password_hash,
        role,
        must_change_password,
    )
    .await
}

/// 通知先 email 付きでユーザーを作成
///
/// email はユーザー本体と同じ INSERT で保存する（作成だけ成功して email の保存に
/// 失敗する、という中途半端な状態を作らない）。email は通知先であり、ログイン識別子ではない。
pub async fn create_with_email(
    pool: &SqlitePool,
    username: &str,
    password_hash: &str,
    role: UserRole,
    must_change_password: bool,
    email: Option<&str>,
) -> Result<User, LbError> {
    insert(
        pool,
        Uuid::new_v4(),
        username,
        password_hash,
        role,
        must_change_password,
        email,
    )
    .await
}

/// ユーザーを特定のIDで作成（テスト用）
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `id` - ユーザーID
/// * `username` - ユーザー名
/// * `password_hash` - bcryptハッシュ化されたパスワード
/// * `role` - ユーザーロール
///
/// # Returns
/// * `Ok(User)` - 作成されたユーザー
/// * `Err(LbError)` - 作成失敗（ユーザー名重複など）
pub async fn create_with_id(
    pool: &SqlitePool,
    id: Uuid,
    username: &str,
    password_hash: &str,
    role: UserRole,
    must_change_password: bool,
) -> Result<User, LbError> {
    insert(
        pool,
        id,
        username,
        password_hash,
        role,
        must_change_password,
        None,
    )
    .await
}

pub(crate) async fn insert<'a>(
    pool: impl sqlx::Executor<'a, Database = sqlx::Sqlite>,
    id: Uuid,
    username: &str,
    password_hash: &str,
    role: UserRole,
    must_change_password: bool,
    email: Option<&str>,
) -> Result<User, LbError> {
    let created_at = Utc::now();

    let role_str = match role {
        UserRole::Admin => "admin",
        UserRole::Viewer => "viewer",
    };

    sqlx::query(
        "INSERT INTO users (id, username, password_hash, role, created_at, last_login, must_change_password, password_changed_at, email)
         VALUES (?, ?, ?, ?, ?, NULL, ?, ?, ?)",
    )
    .bind(id.to_string())
    .bind(username)
    .bind(password_hash)
    .bind(role_str)
    .bind(created_at.to_rfc3339())
    .bind(must_change_password as i32)
    // 作成時は 0。最初のパスワード変更で >0 に bump され、それ以降のみセッション無効化が効く
    .bind(0_i64)
    .bind(email)
    .execute(pool)
    .await
    .map_err(super::registration_requests::map_write_error)?;

    Ok(User {
        id,
        username: username.to_string(),
        password_hash: password_hash.to_string(),
        role,
        created_at,
        last_login: None,
        must_change_password,
        password_changed_at: 0,
        email: email.map(str::to_string),
        service: false,
        disabled: false,
    })
}

/// ユーザー名でユーザーを検索
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `username` - ユーザー名
///
/// # Returns
/// * `Ok(Some(User))` - ユーザーが見つかった
/// * `Ok(None)` - ユーザーが見つからなかった
/// * `Err(LbError)` - 検索失敗
pub async fn find_by_username(pool: &SqlitePool, username: &str) -> Result<Option<User>, LbError> {
    let row = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, password_hash, role, created_at, last_login, must_change_password, password_changed_at, email, service, disabled_at IS NOT NULL AS disabled FROM users WHERE username = ?"
    )
    .bind(username)
    .fetch_optional(pool)
    .await
    .map_err(|e| LbError::Database(format!("Failed to find user: {}", e)))?;

    Ok(row.map(|r| r.into_user()))
}

/// すべてのユーザーを取得
///
/// # Arguments
/// * `pool` - データベース接続プール
///
/// # Returns
/// * `Ok(Vec<User>)` - ユーザー一覧
/// * `Err(LbError)` - 取得失敗
pub async fn list(pool: &SqlitePool) -> Result<Vec<User>, LbError> {
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, password_hash, role, created_at, last_login, must_change_password, password_changed_at, email, service, disabled_at IS NOT NULL AS disabled FROM users ORDER BY created_at DESC"
    )
    .fetch_all(pool)
    .await
    .map_err(|e| LbError::Database(format!("Failed to list users: {}", e)))?;

    Ok(rows.into_iter().map(|r| r.into_user()).collect())
}

/// 任意の管理者ユーザーIDを取得
///
/// # Arguments
/// * `pool` - データベース接続プール
///
/// # Returns
/// * `Ok(Some(Uuid))` - 管理者ユーザーIDが見つかった
/// * `Ok(None)` - 管理者ユーザーが存在しない
/// * `Err(LbError)` - 取得失敗
pub async fn find_any_admin_id(pool: &SqlitePool) -> Result<Option<Uuid>, LbError> {
    let id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM users WHERE role = 'admin' AND disabled_at IS NULL ORDER BY created_at ASC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| LbError::Database(format!("Failed to find admin user: {}", e)))?;

    match id {
        Some(raw) => Uuid::parse_str(&raw)
            .map(Some)
            .map_err(|e| LbError::Database(format!("Invalid admin user id: {}", e))),
        None => Ok(None),
    }
}

/// ユーザーを更新
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `id` - ユーザーID
/// * `username` - 新しいユーザー名（Noneの場合は変更なし）
/// * `password_hash` - 新しいパスワードハッシュ（Noneの場合は変更なし）
/// * `role` - 新しいロール（Noneの場合は変更なし）
///
/// # Returns
/// * `Ok(User)` - 更新されたユーザー
/// * `Err(LbError)` - 更新失敗
pub async fn update(
    pool: &SqlitePool,
    id: Uuid,
    username: Option<&str>,
    password_hash: Option<&str>,
    role: Option<UserRole>,
) -> Result<User, LbError> {
    update_with_email(pool, id, username, password_hash, role, None).await
}

/// ユーザーを更新（通知先 email も同じ UPDATE で保存する）
///
/// `email` は `None` で変更なし、`Some(None)` で解除、`Some(Some(..))` で設定。
/// それ以外の引数は [`update`] と同じ。
pub async fn update_with_email(
    pool: &SqlitePool,
    id: Uuid,
    username: Option<&str>,
    password_hash: Option<&str>,
    role: Option<UserRole>,
    email: Option<Option<&str>>,
) -> Result<User, LbError> {
    update_with_email_by(pool, id, username, password_hash, role, email, "system").await
}

/// Record the real administrator when an API update invalidates invitations.
pub(crate) async fn update_with_email_by(
    pool: &SqlitePool,
    id: Uuid,
    username: Option<&str>,
    password_hash: Option<&str>,
    role: Option<UserRole>,
    email: Option<Option<&str>>,
    actor: &str,
) -> Result<User, LbError> {
    // 読み取り前に書き込み権を取得する。独立した更新が古い値を戻して、
    // ロールやJWT失効時刻、メール等の別列の変更を取り消すことを防ぐ。
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(super::registration_requests::map_write_error)?;
    let current = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, password_hash, role, created_at, last_login, must_change_password, password_changed_at, email, service, disabled_at IS NOT NULL AS disabled FROM users WHERE id = ?",
    )
        .bind(id.to_string())
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|error| LbError::Database(format!("Failed to find user: {error}")))?
        .map(UserRow::into_user)
        .ok_or_else(|| LbError::Database(format!("User not found: {}", id)))?;

    if current.service {
        return Err(LbError::Common(CommonError::Validation(
            "A service account has no password, email or role to change".into(),
        )));
    }
    require_current_admin(&mut transaction, actor).await?;

    let new_username = username.unwrap_or(&current.username);
    if new_username != current.username {
        cancel_login_invitations(&mut transaction, id, actor).await?;
    }
    // 以前のログイン名へ届いたリンクや、管理者が設定し直す前のリンクを使わせない
    if new_username != current.username || password_hash.is_some() {
        super::password_reset_tokens::revoke(&mut transaction, &id.to_string()).await?;
    }
    let new_password_hash = password_hash.unwrap_or(&current.password_hash);
    let new_role = role.unwrap_or(current.role);
    let role_str = match new_role {
        UserRole::Admin => "admin",
        UserRole::Viewer => "viewer",
    };
    // パスワードが変更される場合は must_change_password フラグを有効化
    let new_must_change_password = if password_hash.is_some() {
        true
    } else {
        current.must_change_password
    };
    // パスワードまたはロール変更時は既存JWTを失効させる。
    // JWTに埋め込まれた変更前のロールで管理権限を使い続けることを防ぐ。
    let new_password_changed_at = if password_hash.is_some() || new_role != current.role {
        std::cmp::max(
            Utc::now().timestamp_millis(),
            current.password_changed_at + 1,
        )
    } else {
        current.password_changed_at
    };
    let new_email = match email {
        Some(email) => email.map(str::to_string),
        None => current.email.clone(),
    };

    sqlx::query("UPDATE users SET username = ?, password_hash = ?, role = ?, must_change_password = ?, password_changed_at = ?, email = ? WHERE id = ?")
        .bind(new_username)
        .bind(new_password_hash)
        .bind(role_str)
        .bind(new_must_change_password)
        .bind(new_password_changed_at)
        .bind(new_email.as_deref())
        .bind(id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(super::registration_requests::map_write_error)?;
    if new_role != current.role {
        record(
            &mut transaction,
            actor,
            Target::User(&id.to_string()),
            "role",
            Some(json!({"role": current.role})),
            json!({"role": new_role}),
        )
        .await?;
    }
    transaction
        .commit()
        .await
        .map_err(super::registration_requests::map_write_error)?;

    Ok(User {
        id,
        username: new_username.to_string(),
        password_hash: new_password_hash.to_string(),
        role: new_role,
        created_at: current.created_at,
        last_login: current.last_login,
        must_change_password: new_must_change_password,
        password_changed_at: new_password_changed_at,
        email: new_email,
        service: current.service,
        disabled: current.disabled,
    })
}

/// 最終ログイン日時を更新
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `id` - ユーザーID
///
/// # Returns
/// * `Ok(())` - 更新成功
/// * `Err(LbError)` - 更新失敗
pub async fn update_last_login(pool: &SqlitePool, id: Uuid) -> Result<(), LbError> {
    let now = Utc::now();

    sqlx::query("UPDATE users SET last_login = ? WHERE id = ?")
        .bind(now.to_rfc3339())
        .bind(id.to_string())
        .execute(pool)
        .await
        .map_err(|e| LbError::Database(format!("Failed to update last login: {}", e)))?;

    Ok(())
}

/// ユーザーを削除
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `id` - ユーザーID
///
/// # Returns
/// * `Ok(())` - 削除成功
/// * `Err(LbError)` - 削除失敗
pub async fn delete(pool: &SqlitePool, id: Uuid) -> Result<(), LbError> {
    delete_by(pool, id, "system").await
}

// Call before changing or removing the username, while holding the write lock.
async fn cancel_login_invitations(
    tx: &mut sqlx::SqliteConnection,
    id: Uuid,
    actor: &str,
) -> Result<(), LbError> {
    // The username is the identity checked by invitation acceptance. The
    // notification email is independent and can be shared by several users.
    let cancelled = sqlx::query_as::<_, (String, String, String, bool)>(
        "DELETE FROM organization_invitations
         WHERE email=(SELECT username FROM users WHERE id=?)
         RETURNING id,organization_id,role,expires_at<=unixepoch()",
    )
    .bind(id.to_string())
    .fetch_all(&mut *tx)
    .await
    .map_err(super::registration_requests::map_write_error)?;
    for (invitation, organization, role, expired) in cancelled {
        sqlx::query(
            "INSERT INTO organization_events(occurred_at,actor_id,organization_id,action,before_json,after_json)
             VALUES(?,?,?,?,?,'null')",
        )
        .bind(Utc::now().to_rfc3339())
        .bind(if expired { "system" } else { actor })
        .bind(organization)
        .bind(if expired { "expired" } else { "cancel" })
        .bind(serde_json::json!({"id": invitation, "role": role, "user_id": id}).to_string())
        .execute(&mut *tx).await.map_err(super::registration_requests::map_write_error)?;
    }
    Ok(())
}

/// Cancel all invites for the login address in the same write transaction as deletion.
pub(crate) async fn delete_by(pool: &SqlitePool, id: Uuid, actor: &str) -> Result<(), LbError> {
    // Serialize the membership check and deletion with invitation acceptance.
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(super::registration_requests::map_write_error)?;
    let member: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM organization_memberships WHERE user_id=?)")
            .bind(id.to_string())
            .fetch_one(&mut *tx)
            .await
            .map_err(super::registration_requests::map_write_error)?;
    if member {
        return Err(LbError::Conflict("Remove all organization memberships before deleting this account. Assign a replacement for any last organization administrator first.".into()));
    }
    require_current_admin(&mut tx, actor).await?;
    let before: Option<(String, bool, bool)> =
        sqlx::query_as("SELECT role,service,disabled_at IS NOT NULL FROM users WHERE id=?")
            .bind(id.to_string())
            .fetch_optional(&mut *tx)
            .await
            .map_err(super::registration_requests::map_write_error)?;
    let Some((role, service, disabled)) = before else {
        return Ok(());
    };
    cancel_login_invitations(&mut tx, id, actor).await?;
    let account = id.to_string();
    revoke(&mut tx, actor, "revoke", Scope::Account(&account)).await?;
    record(
        &mut tx,
        actor,
        Target::User(&account),
        "delete",
        Some(json!({"role": role, "service": service, "disabled": disabled})),
        serde_json::Value::Null,
    )
    .await?;
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(super::registration_requests::map_write_error)?;
    tx.commit()
        .await
        .map_err(super::registration_requests::map_write_error)?;

    Ok(())
}

/// Re-check a deciding administrator inside the transaction of the decision.
/// "system" is this program itself, for example a password reset by its owner.
async fn require_current_admin(tx: &mut SqliteConnection, actor: &str) -> Result<(), LbError> {
    if actor == "system" {
        return Ok(());
    }
    // The built-in development administrator has no database row.
    #[cfg(debug_assertions)]
    if actor == Uuid::nil().to_string() {
        return Ok(());
    }
    let current: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND role='admin' AND disabled_at IS NULL)",
    )
    .bind(actor)
    .fetch_one(tx)
    .await
    .map_err(super::registration_requests::map_write_error)?;
    if current {
        Ok(())
    } else {
        Err(LbError::Authorization("Admin access required".into()))
    }
}

/// Disable an account in the caller's transaction: its sessions, its sign-in and
/// every key that depends on it end together.
pub(crate) async fn disable(
    tx: &mut SqliteConnection,
    id: Uuid,
    actor: &str,
) -> Result<(), LbError> {
    let error = super::registration_requests::map_write_error;
    let account = id.to_string();
    let disabled: bool = sqlx::query_scalar("SELECT disabled_at IS NOT NULL FROM users WHERE id=?")
        .bind(&account)
        .fetch_optional(&mut *tx)
        .await
        .map_err(error)?
        .ok_or_else(|| LbError::NotFound("User not found".into()))?;
    if disabled {
        return Err(LbError::Conflict("The account is already disabled".into()));
    }
    let last_organization_admin: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM organization_memberships m
         JOIN users me ON me.id=m.user_id AND me.service=0
         WHERE m.user_id=?1 AND m.role='admin' AND NOT EXISTS(
           SELECT 1 FROM organization_memberships other JOIN users u ON u.id=other.user_id
           WHERE other.organization_id=m.organization_id AND other.role='admin'
             AND other.user_id<>?1 AND u.service=0 AND u.disabled_at IS NULL))",
    )
    .bind(&account)
    .fetch_one(&mut *tx)
    .await
    .map_err(error)?;
    if last_organization_admin {
        return Err(LbError::Conflict(
            "Assign another administrator to every organization this account administers first"
                .into(),
        ));
    }
    let now = Utc::now();
    sqlx::query(
        "UPDATE users SET disabled_at=?,password_changed_at=MAX(?,password_changed_at+1)
         WHERE id=?",
    )
    .bind(now.to_rfc3339())
    .bind(now.timestamp_millis())
    .bind(&account)
    .execute(&mut *tx)
    .await
    .map_err(error)?;
    revoke(tx, actor, "revoke", Scope::Account(&account)).await?;
    record(
        tx,
        actor,
        Target::User(&account),
        "disable",
        Some(json!({"disabled": false})),
        json!({"disabled": true}),
    )
    .await
}

/// Create an account that holds keys and memberships but can never sign in.
pub(crate) async fn insert_service(
    tx: &mut SqliteConnection,
    name: &str,
    organizations: &[String],
    actor: &str,
) -> Result<User, LbError> {
    let id = Uuid::new_v4();
    let mut user = insert(&mut *tx, id, name, "", UserRole::Viewer, false, None).await?;
    sqlx::query("UPDATE users SET service=1 WHERE id=?")
        .bind(id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(super::registration_requests::map_write_error)?;
    user.service = true;
    record(
        tx,
        actor,
        Target::User(&id.to_string()),
        "create_service",
        None,
        json!({"service": true, "organization_ids": organizations}),
    )
    .await?;
    Ok(user)
}

/// IDでユーザーを検索
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `id` - ユーザーID
///
/// # Returns
/// * `Ok(Some(User))` - ユーザーが見つかった
/// * `Ok(None)` - ユーザーが見つからなかった
/// * `Err(LbError)` - 検索失敗
pub async fn find_by_id(pool: &SqlitePool, id: Uuid) -> Result<Option<User>, LbError> {
    let row = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, password_hash, role, created_at, last_login, must_change_password, password_changed_at, email, service, disabled_at IS NOT NULL AS disabled FROM users WHERE id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(pool)
    .await
    .map_err(|e| LbError::Database(format!("Failed to find user: {}", e)))?;

    Ok(row.map(|r| r.into_user()))
}

/// 初回起動チェック（ユーザーが0人かどうか）
///
/// # Arguments
/// * `pool` - データベース接続プール
///
/// # Returns
/// * `Ok(true)` - ユーザーが0人（初回起動）
/// * `Ok(false)` - ユーザーが存在する
/// * `Err(LbError)` - チェック失敗
pub async fn is_first_boot(pool: &SqlitePool) -> Result<bool, LbError> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await
        .map_err(|e| LbError::Database(format!("Failed to check first boot: {}", e)))?;

    Ok(count == 0)
}

/// 最後の管理者チェック（削除前の検証用）
///
/// # Arguments
/// * `pool` - データベース接続プール
/// * `user_id` - 削除しようとしているユーザーID
///
/// # Returns
/// * `Ok(true)` - このユーザーは最後の管理者（削除不可）
/// * `Ok(false)` - このユーザーを削除しても他に管理者がいる
/// * `Err(LbError)` - チェック失敗
pub async fn is_last_admin(pool: &SqlitePool, user_id: Uuid) -> Result<bool, LbError> {
    // 対象ユーザーが管理者かチェック
    let user = find_by_id(pool, user_id)
        .await?
        .ok_or_else(|| LbError::Database(format!("User not found: {}", user_id)))?;

    if user.role != UserRole::Admin || user.disabled {
        // 有効な管理者でなければ最後の管理者ではない
        return Ok(false);
    }

    // 管理者の総数をカウント
    let admin_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE role = 'admin' AND disabled_at IS NULL",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| LbError::Database(format!("Failed to count admins: {}", e)))?;

    // 管理者が1人だけの場合、このユーザーは最後の管理者
    Ok(admin_count == 1)
}

/// must_change_password フラグをクリア
pub async fn clear_must_change_password(pool: &SqlitePool, id: Uuid) -> Result<(), LbError> {
    sqlx::query("UPDATE users SET must_change_password = 0 WHERE id = ?")
        .bind(id.to_string())
        .execute(pool)
        .await
        .map_err(|e| LbError::Database(format!("Failed to clear must_change_password: {}", e)))?;
    Ok(())
}

/// 通知先（email を設定済みの管理者）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NotificationRecipient {
    /// ユーザー名
    pub username: String,
    /// 通知先メールアドレス
    pub email: String,
}

/// 通知先メールアドレスを設定する（`None` で解除）
///
/// email は通知先であり、ログイン識別子ではない（SPEC #777 FR-001）。
pub async fn set_email(pool: &SqlitePool, id: Uuid, email: Option<&str>) -> Result<(), LbError> {
    let result = sqlx::query("UPDATE users SET email = ? WHERE id = ?")
        .bind(email)
        .bind(id.to_string())
        .execute(pool)
        .await
        .map_err(|e| LbError::Database(format!("Failed to update user email: {}", e)))?;

    if result.rows_affected() == 0 {
        return Err(LbError::Database(format!("User not found: {}", id)));
    }
    Ok(())
}

/// 運用通知の宛先（email を設定済みの管理者）をユーザー名順で取得する
pub async fn list_notification_recipients(
    pool: &SqlitePool,
) -> Result<Vec<NotificationRecipient>, LbError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT username, email FROM users
         WHERE role = 'admin' AND disabled_at IS NULL
           AND email IS NOT NULL AND email != ''
         ORDER BY username ASC",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| LbError::Database(format!("Failed to list notification recipients: {}", e)))?;

    Ok(rows
        .into_iter()
        .map(|(username, email)| NotificationRecipient { username, email })
        .collect())
}

// SQLiteからの行取得用の内部型
#[derive(sqlx::FromRow)]
struct UserRow {
    id: String,
    username: String,
    password_hash: String,
    role: String,
    created_at: String,
    last_login: Option<String>,
    must_change_password: i32,
    #[sqlx(default)]
    password_changed_at: i64,
    #[sqlx(default)]
    email: Option<String>,
    #[sqlx(default)]
    service: bool,
    #[sqlx(default)]
    disabled: bool,
}

impl UserRow {
    fn into_user(self) -> User {
        let id = Uuid::parse_str(&self.id).unwrap();
        let role = match self.role.as_str() {
            "admin" => UserRole::Admin,
            "viewer" => UserRole::Viewer,
            _ => UserRole::Viewer, // デフォルト
        };
        let created_at = DateTime::parse_from_rfc3339(&self.created_at)
            .unwrap()
            .with_timezone(&Utc);
        let last_login = self.last_login.as_ref().and_then(|s| {
            DateTime::parse_from_rfc3339(s)
                .ok()
                .map(|dt| dt.with_timezone(&Utc))
        });

        User {
            id,
            username: self.username,
            password_hash: self.password_hash,
            role,
            created_at,
            last_login,
            must_change_password: self.must_change_password != 0,
            password_changed_at: self.password_changed_at,
            email: self.email.filter(|email| !email.is_empty()),
            service: self.service,
            disabled: self.disabled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup_test_db() -> SqlitePool {
        crate::db::test_utils::test_db_pool().await
    }

    #[tokio::test]
    async fn test_create_and_find_user() {
        let pool = setup_test_db().await;

        let user = create(&pool, "testuser", "hash123", UserRole::Admin, false)
            .await
            .expect("Failed to create user");

        assert_eq!(user.username, "testuser");
        assert_eq!(user.role, UserRole::Admin);

        let found = find_by_username(&pool, "testuser")
            .await
            .expect("Failed to find user");
        assert!(found.is_some());
        assert_eq!(found.unwrap().username, "testuser");
    }

    #[tokio::test]
    async fn test_is_first_boot() {
        let pool = setup_test_db().await;

        assert!(is_first_boot(&pool).await.unwrap());

        create(&pool, "firstuser", "hash", UserRole::Admin, false)
            .await
            .unwrap();

        assert!(!is_first_boot(&pool).await.unwrap());
    }

    #[tokio::test]
    async fn test_is_last_admin() {
        let pool = setup_test_db().await;

        let admin = create(&pool, "admin", "hash", UserRole::Admin, false)
            .await
            .unwrap();

        assert!(is_last_admin(&pool, admin.id).await.unwrap());

        let _admin2 = create(&pool, "admin2", "hash", UserRole::Admin, false)
            .await
            .unwrap();

        assert!(!is_last_admin(&pool, admin.id).await.unwrap());
    }

    #[tokio::test]
    async fn test_find_by_id() {
        let pool = setup_test_db().await;
        let user = create(&pool, "findme", "hash", UserRole::Viewer, false)
            .await
            .unwrap();

        let found = find_by_id(&pool, user.id).await.unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().username, "findme");
    }

    #[tokio::test]
    async fn test_find_by_id_nonexistent() {
        let pool = setup_test_db().await;
        let found = find_by_id(&pool, Uuid::new_v4()).await.unwrap();
        assert!(found.is_none());
    }

    #[tokio::test]
    async fn test_find_by_username_nonexistent() {
        let pool = setup_test_db().await;
        let found = find_by_username(&pool, "ghost").await.unwrap();
        assert!(found.is_none());
    }

    #[tokio::test]
    async fn test_duplicate_username_error() {
        let pool = setup_test_db().await;
        create(&pool, "dup", "hash", UserRole::Admin, false)
            .await
            .unwrap();
        let result = create(&pool, "dup", "hash2", UserRole::Viewer, false).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_delete_user() {
        let pool = setup_test_db().await;
        let user = create(&pool, "todelete", "hash", UserRole::Viewer, false)
            .await
            .unwrap();

        delete(&pool, user.id).await.unwrap();
        let found = find_by_id(&pool, user.id).await.unwrap();
        assert!(found.is_none());
    }

    #[tokio::test]
    async fn test_update_user_username() {
        let pool = setup_test_db().await;
        let user = create(&pool, "original", "hash", UserRole::Viewer, false)
            .await
            .unwrap();

        let updated = update(&pool, user.id, Some("renamed"), None, None)
            .await
            .unwrap();
        assert_eq!(updated.username, "renamed");
    }

    #[tokio::test]
    async fn test_update_user_role() {
        let pool = setup_test_db().await;
        let user = create(&pool, "roleuser", "hash", UserRole::Viewer, false)
            .await
            .unwrap();

        let updated = update(&pool, user.id, None, None, Some(UserRole::Admin))
            .await
            .unwrap();
        assert_eq!(updated.role, UserRole::Admin);
    }

    #[tokio::test]
    async fn test_update_last_login() {
        let pool = setup_test_db().await;
        let user = create(&pool, "loginuser", "hash", UserRole::Admin, false)
            .await
            .unwrap();
        assert!(user.last_login.is_none());

        update_last_login(&pool, user.id).await.unwrap();
        let found = find_by_id(&pool, user.id).await.unwrap().unwrap();
        assert!(found.last_login.is_some());
    }

    #[tokio::test]
    async fn test_list_users() {
        let pool = setup_test_db().await;
        assert!(list(&pool).await.unwrap().is_empty());

        create(&pool, "u1", "h", UserRole::Admin, false)
            .await
            .unwrap();
        create(&pool, "u2", "h", UserRole::Viewer, false)
            .await
            .unwrap();

        let users = list(&pool).await.unwrap();
        assert_eq!(users.len(), 2);
    }

    #[tokio::test]
    async fn test_find_any_admin_id() {
        let pool = setup_test_db().await;

        assert!(find_any_admin_id(&pool).await.unwrap().is_none());

        let admin = create(&pool, "adm", "h", UserRole::Admin, false)
            .await
            .unwrap();
        let found = find_any_admin_id(&pool).await.unwrap();
        assert_eq!(found, Some(admin.id));
    }

    #[tokio::test]
    async fn test_clear_must_change_password() {
        let pool = setup_test_db().await;
        let user = create(&pool, "chgpw", "h", UserRole::Admin, true)
            .await
            .unwrap();
        assert!(user.must_change_password);

        clear_must_change_password(&pool, user.id).await.unwrap();
        let found = find_by_id(&pool, user.id).await.unwrap().unwrap();
        assert!(!found.must_change_password);
    }

    #[tokio::test]
    async fn test_is_last_admin_viewer_not_admin() {
        let pool = setup_test_db().await;
        let viewer = create(&pool, "v", "h", UserRole::Viewer, false)
            .await
            .unwrap();
        assert!(!is_last_admin(&pool, viewer.id).await.unwrap());
    }

    #[tokio::test]
    async fn test_create_with_id() {
        let pool = setup_test_db().await;
        let fixed_id = Uuid::parse_str("12345678-1234-1234-1234-123456789abc").unwrap();
        let user = create_with_id(
            &pool,
            fixed_id,
            "fixed_id_user",
            "hash",
            UserRole::Admin,
            false,
        )
        .await
        .unwrap();
        assert_eq!(user.id, fixed_id);
        assert_eq!(user.username, "fixed_id_user");

        let found = find_by_id(&pool, fixed_id).await.unwrap().unwrap();
        assert_eq!(found.id, fixed_id);
    }

    #[tokio::test]
    async fn test_update_nonexistent_user_returns_error() {
        let pool = setup_test_db().await;
        let result = update(&pool, Uuid::new_v4(), Some("new_name"), None, None).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_update_password_hash() {
        let pool = setup_test_db().await;
        let user = create(&pool, "pwuser", "old_hash", UserRole::Viewer, false)
            .await
            .unwrap();
        let updated = update(&pool, user.id, None, Some("new_hash"), None)
            .await
            .unwrap();
        assert_eq!(updated.password_hash, "new_hash");

        let found = find_by_id(&pool, user.id).await.unwrap().unwrap();
        assert_eq!(found.password_hash, "new_hash");
    }

    #[tokio::test]
    async fn test_is_last_admin_nonexistent_user() {
        let pool = setup_test_db().await;
        let result = is_last_admin(&pool, Uuid::new_v4()).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_create_must_change_password_false() {
        let pool = setup_test_db().await;
        let user = create(&pool, "no_change", "hash", UserRole::Viewer, false)
            .await
            .unwrap();
        assert!(!user.must_change_password);
        let found = find_by_id(&pool, user.id).await.unwrap().unwrap();
        assert!(!found.must_change_password);
    }

    #[tokio::test]
    async fn test_update_preserves_created_at_and_last_login() {
        let pool = setup_test_db().await;
        let user = create(&pool, "preserve_fields", "hash", UserRole::Admin, false)
            .await
            .unwrap();
        update_last_login(&pool, user.id).await.unwrap();

        let before = find_by_id(&pool, user.id).await.unwrap().unwrap();
        let updated = update(&pool, user.id, Some("new_name"), None, None)
            .await
            .unwrap();

        assert_eq!(updated.created_at, before.created_at);
        assert_eq!(updated.last_login, before.last_login);
    }

    #[tokio::test]
    async fn test_email_is_null_until_set_and_can_be_cleared() {
        let pool = setup_test_db().await;
        let user = create(&pool, "mail_user", "hash", UserRole::Admin, false)
            .await
            .unwrap();
        assert_eq!(user.email, None);
        assert_eq!(
            find_by_id(&pool, user.id).await.unwrap().unwrap().email,
            None
        );

        set_email(&pool, user.id, Some("ops@example.com"))
            .await
            .unwrap();
        let found = find_by_username(&pool, "mail_user").await.unwrap().unwrap();
        assert_eq!(found.email.as_deref(), Some("ops@example.com"));
        assert_eq!(
            list(&pool).await.unwrap()[0].email.as_deref(),
            Some("ops@example.com")
        );

        set_email(&pool, user.id, None).await.unwrap();
        assert_eq!(
            find_by_id(&pool, user.id).await.unwrap().unwrap().email,
            None
        );
    }

    #[tokio::test]
    async fn test_set_email_on_nonexistent_user_returns_error() {
        let pool = setup_test_db().await;
        let result = set_email(&pool, Uuid::new_v4(), Some("ops@example.com")).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_update_keeps_email() {
        let pool = setup_test_db().await;
        let user = create(&pool, "keeps_mail", "hash", UserRole::Viewer, false)
            .await
            .unwrap();
        set_email(&pool, user.id, Some("keep@example.com"))
            .await
            .unwrap();

        let updated = update(&pool, user.id, Some("renamed"), None, Some(UserRole::Admin))
            .await
            .unwrap();
        assert_eq!(updated.email.as_deref(), Some("keep@example.com"));
        assert_eq!(
            find_by_id(&pool, user.id)
                .await
                .unwrap()
                .unwrap()
                .email
                .as_deref(),
            Some("keep@example.com")
        );
    }

    #[tokio::test]
    async fn test_notification_recipients_are_admins_with_email_ordered_by_username() {
        let pool = setup_test_db().await;
        assert!(list_notification_recipients(&pool)
            .await
            .unwrap()
            .is_empty());

        for (username, role, email) in [
            ("zoe", UserRole::Admin, Some("zoe@example.com")),
            ("adam", UserRole::Admin, Some("adam@example.com")),
            ("no_mail_admin", UserRole::Admin, None),
            ("viewer", UserRole::Viewer, Some("viewer@example.com")),
        ] {
            let user = create(&pool, username, "hash", role, false).await.unwrap();
            set_email(&pool, user.id, email).await.unwrap();
        }

        assert_eq!(
            list_notification_recipients(&pool).await.unwrap(),
            vec![
                NotificationRecipient {
                    username: "adam".to_string(),
                    email: "adam@example.com".to_string(),
                },
                NotificationRecipient {
                    username: "zoe".to_string(),
                    email: "zoe@example.com".to_string(),
                },
            ]
        );
    }

    #[tokio::test]
    async fn test_create_with_email_stores_the_address_with_the_user() {
        let pool = setup_test_db().await;
        let user = create_with_email(
            &pool,
            "with_mail",
            "hash",
            UserRole::Admin,
            true,
            Some("ops@example.com"),
        )
        .await
        .unwrap();
        assert_eq!(user.email.as_deref(), Some("ops@example.com"));
        let found = find_by_id(&pool, user.id).await.unwrap().unwrap();
        assert_eq!(found.email.as_deref(), Some("ops@example.com"));
        assert!(found.must_change_password);

        let without =
            create_with_email(&pool, "without_mail", "hash", UserRole::Viewer, false, None)
                .await
                .unwrap();
        assert_eq!(without.email, None);
    }

    #[tokio::test]
    async fn test_update_with_email_sets_keeps_and_clears_in_one_update() {
        let pool = setup_test_db().await;
        let user = create(&pool, "mail_update", "hash", UserRole::Viewer, false)
            .await
            .unwrap();

        let set = update_with_email(
            &pool,
            user.id,
            None,
            None,
            Some(UserRole::Admin),
            Some(Some("ops@example.com")),
        )
        .await
        .unwrap();
        assert_eq!(set.role, UserRole::Admin);
        assert_eq!(set.email.as_deref(), Some("ops@example.com"));

        let kept = update_with_email(&pool, user.id, Some("renamed"), None, None, None)
            .await
            .unwrap();
        assert_eq!(kept.email.as_deref(), Some("ops@example.com"));

        let cleared = update_with_email(&pool, user.id, None, None, None, Some(None))
            .await
            .unwrap();
        assert_eq!(cleared.email, None);
        let found = find_by_id(&pool, user.id).await.unwrap().unwrap();
        assert_eq!(found.email, None);
        assert_eq!(found.username, "renamed");
        assert_eq!(found.role, UserRole::Admin);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_update_with_email_concurrent_demotion_preserves_role_email_and_revocation() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .min_connections(2)
            .max_connections(2)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        create(&pool, "remaining-admin", "hash", UserRole::Admin, false)
            .await
            .unwrap();
        let target = create(&pool, "concurrent-update", "hash", UserRole::Admin, false)
            .await
            .unwrap();
        let mut previous_revocation = target.password_changed_at;

        for round in 0..64 {
            let promoted = update(&pool, target.id, None, None, Some(UserRole::Admin))
                .await
                .unwrap();
            assert!(promoted.password_changed_at >= previous_revocation);
            let email = format!("round-{round}@example.com");
            let (demotion, email_update) = tokio::join!(
                update(&pool, target.id, None, None, Some(UserRole::Viewer)),
                update_with_email(&pool, target.id, None, None, None, Some(Some(&email))),
            );
            let demoted = demotion.unwrap();
            email_update.unwrap();
            let found = find_by_id(&pool, target.id).await.unwrap().unwrap();
            assert_eq!(found.role, UserRole::Viewer, "round {round}");
            assert_eq!(
                found.email.as_deref(),
                Some(email.as_str()),
                "round {round}"
            );
            assert!(
                found.password_changed_at >= demoted.password_changed_at,
                "round {round}: session revocation must never be rolled back"
            );
            assert!(found.password_changed_at > promoted.password_changed_at);
            previous_revocation = found.password_changed_at;
        }
    }

    #[tokio::test]
    async fn test_update_with_email_single_connection_pool() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let user = create(&pool, "single-connection", "hash", UserRole::Viewer, false)
            .await
            .unwrap();
        let updated = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            update_with_email(
                &pool,
                user.id,
                None,
                None,
                None,
                Some(Some("ops@example.com")),
            ),
        )
        .await
        .expect("update must use only its transaction connection")
        .unwrap();
        assert_eq!(updated.email.as_deref(), Some("ops@example.com"));
    }
}
