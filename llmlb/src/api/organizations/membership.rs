use super::*;
use crate::db::api_keys::{revoke, KeyState, Scope};
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

const MISSING: StatusCode = StatusCode::NOT_FOUND;
const CONFLICT: StatusCode = StatusCode::CONFLICT;
const DONE: StatusCode = StatusCode::NO_CONTENT;
type Tx = Transaction<'static, Sqlite>;

#[derive(Deserialize)]
pub(crate) struct Name {
    name: String,
}
#[derive(Deserialize)]
pub(crate) struct Admin {
    user_id: Uuid,
}
#[derive(Deserialize)]
pub(crate) struct Role {
    role: String,
}
#[derive(Deserialize)]
pub(crate) struct Invite {
    email: String,
    role: String,
}
#[derive(Deserialize)]
pub(crate) struct Join {
    code: String,
    password: String,
}

fn valid_role(role: &str) -> Result<()> {
    if matches!(role, "admin" | "member") {
        Ok(())
    } else {
        Err(BAD)
    }
}

pub(crate) async fn write(pool: &SqlitePool) -> Result<Tx> {
    pool.begin_with("BEGIN IMMEDIATE").await.map_err(|_| ERROR)
}

async fn global(pool: &SqlitePool, actor: &Claims) -> Result<Tx> {
    let mut tx = write(pool).await?;
    authorize(&mut tx, actor).await?;
    Ok(tx)
}

// An unknown organization and an inaccessible one have the same response.
pub(crate) async fn manage(db: &mut SqliteConnection, actor: &Claims, id: &str) -> Result<()> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users u JOIN organizations o ON o.id=?
 LEFT JOIN organization_memberships m ON m.organization_id=o.id AND m.user_id=u.id
 WHERE u.id=? AND u.password_changed_at<=? AND u.must_change_password=0 AND u.disabled_at IS NULL
 AND o.state='active' AND (u.role='admin' OR m.role='admin'))",
    )
    .bind(id)
    .bind(&actor.sub)
    .bind(actor.password_changed_at)
    .fetch_one(db)
    .await
    .map_err(|_| ERROR)?;
    if allowed {
        Ok(())
    } else {
        Err(MISSING)
    }
}

pub(crate) async fn record(
    db: &mut SqliteConnection,
    actor: &str,
    id: &str,
    action: &str,
    before: Value,
    after: Value,
) -> Result<()> {
    sqlx::query("INSERT INTO organization_events(occurred_at,actor_id,organization_id,action,before_json,after_json)
 VALUES(?,?,?,?,?,?)")
 .bind(chrono::Utc::now().to_rfc3339()).bind(actor).bind(id).bind(action)
 .bind(before.to_string()).bind(after.to_string()).execute(db).await.map_err(|_|ERROR)?;
    Ok(())
}

async fn finish(tx: Tx) -> Result<StatusCode> {
    tx.commit().await.map_err(|_| ERROR)?;
    Ok(DONE)
}

pub(crate) async fn rename(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<Name>,
) -> Result<Json<Value>> {
    let (name, key) = names(&input.name)?;
    let mut tx = global(&s.db_pool, &c).await?;
    let old: String =
        sqlx::query_scalar("SELECT name FROM organizations WHERE id=? AND state='active'")
            .bind(&id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| ERROR)?
            .ok_or(MISSING)?;
    sqlx::query("UPDATE organizations SET name=?,comparison_name=? WHERE id=?")
        .bind(name)
        .bind(key)
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(conflict)?;
    record(
        &mut tx,
        &c.sub,
        &id,
        "rename",
        json!({"name":old}),
        json!({"name":name}),
    )
    .await?;
    authorize(&mut tx, &c).await?;
    finish(tx).await?;
    Ok(Json(json!({"id":id,"name":name})))
}

fn conflict(e: sqlx::Error) -> StatusCode {
    if e.as_database_error()
        .is_some_and(|e| e.is_unique_violation())
    {
        CONFLICT
    } else {
        ERROR
    }
}

#[derive(Serialize, sqlx::FromRow)]
struct Member {
    user_id: String,
    username: String,
    role: String,
    service: bool,
    disabled: bool,
    only_membership: bool,
}
#[derive(Serialize, sqlx::FromRow)]
struct Invitation {
    id: String,
    email: String,
    role: String,
    expires_at: i64,
}
#[derive(Serialize, sqlx::FromRow)]
struct Membership {
    id: String,
    state: String,
    name: String,
    role: String,
}
#[derive(Serialize, sqlx::FromRow)]
struct PersonalInvite {
    id: String,
    name: String,
    role: String,
    expires_at: i64,
}

async fn roster(db: &mut SqliteConnection, id: &str) -> Result<(Vec<Member>, Vec<Invitation>)> {
    let people=sqlx::query_as::<_,Member>(
 "SELECT m.user_id,u.username,m.role,u.service,u.disabled_at IS NOT NULL AS disabled,NOT EXISTS(
 SELECT 1 FROM organization_memberships other WHERE other.user_id=m.user_id AND other.organization_id<>m.organization_id
 ) AS only_membership FROM organization_memberships m JOIN users u ON u.id=m.user_id
 WHERE m.organization_id=? ORDER BY u.username")
 .bind(id).fetch_all(&mut *db).await.map_err(|_|ERROR)?;
    let invites = sqlx::query_as::<_, Invitation>(
        "SELECT id,email,role,expires_at FROM organization_invitations
 WHERE organization_id=? AND expires_at>unixepoch() ORDER BY expires_at,id",
    )
    .bind(id)
    .fetch_all(db)
    .await
    .map_err(|_| ERROR)?;
    Ok((people, invites))
}

pub(crate) async fn members(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    let mut tx = s.db_pool.begin().await.map_err(|_| ERROR)?;
    manage(&mut tx, &c, &id).await?;
    let (people, invites) = roster(&mut tx, &id).await?;
    let mut response = json!({"invitations":invites});
    if authorize(&mut tx, &c).await.is_ok() {
        response["losing_last_membership"] =
            json!(people.iter().filter(|p| p.only_membership).count());
        response["active_api_keys"] = json!(crate::db::api_keys::list(&mut *tx, Some(&id))
            .await
            .map_err(|_| ERROR)?
            .iter()
            .filter(|key| matches!(key.state(chrono::Utc::now()), Ok(KeyState::Active)))
            .count());
    }
    response["members"] = json!(people
        .iter()
        .map(
            |p| json!({"user_id":p.user_id,"username":p.username,"role":p.role,
            "service":p.service,"disabled":p.disabled})
        )
        .collect::<Vec<_>>());
    Ok(Json(response))
}

pub(crate) async fn archive(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<Name>,
) -> Result<StatusCode> {
    let (_, key) = names(&input.name)?;
    let mut tx = global(&s.db_pool, &c).await?;
    let (people, invites) = roster(&mut tx, &id).await?;
    let changed=sqlx::query("UPDATE organizations SET state='archived' WHERE id=? AND state='active' AND comparison_name=?")
 .bind(&id).bind(key).execute(&mut *tx).await.map_err(|_|ERROR)?;
    if changed.rows_affected() != 1 {
        return Err(CONFLICT);
    }
    for member in people {
        record(
            &mut tx,
            &c.sub,
            &id,
            "remove",
            json!({"user_id":member.user_id,"role":member.role}),
            Value::Null,
        )
        .await?;
    }
    for invite in invites {
        record(
            &mut tx,
            &c.sub,
            &id,
            "cancel",
            json!({"id":invite.id,"role":invite.role}),
            Value::Null,
        )
        .await?;
    }
    revoke(&mut tx, &c.sub, "revoke", Scope::Organization(&id))
        .await
        .map_err(|_| ERROR)?;
    sqlx::query("DELETE FROM organization_memberships WHERE organization_id=?")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ERROR)?;
    sqlx::query("DELETE FROM organization_invitations WHERE organization_id=?")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(|_| ERROR)?;
    record(
        &mut tx,
        &c.sub,
        &id,
        "archive",
        json!("active"),
        json!("archived"),
    )
    .await?;
    finish(tx).await
}

pub(crate) async fn restore(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<Admin>,
) -> Result<StatusCode> {
    let mut tx = global(&s.db_pool, &c).await?;
    let changed =
        sqlx::query("UPDATE organizations SET state='active' WHERE id=? AND state='archived'")
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(conflict)?;
    if changed.rows_affected() != 1 {
        return Err(CONFLICT);
    }
    add_member(&mut tx, &id, &input.user_id.to_string(), "admin", &c.sub).await?;
    record(
        &mut tx,
        &c.sub,
        &id,
        "restore",
        json!("archived"),
        json!("active"),
    )
    .await?;
    finish(tx).await
}

/// Add an account that a person signs in with.
pub(crate) async fn add_member(
    db: &mut SqliteConnection,
    id: &str,
    user: &str,
    role: &str,
    actor: &str,
) -> Result<()> {
    valid_role(role)?;
    insert_member(db, id, user, role, actor, false).await
}

/// Add a new service account. Organizations cannot add one themselves.
pub(crate) async fn add_service(
    db: &mut SqliteConnection,
    id: &str,
    user: &str,
    actor: &str,
) -> Result<()> {
    insert_member(db, id, user, "member", actor, true).await
}

async fn insert_member(
    db: &mut SqliteConnection,
    id: &str,
    user: &str,
    role: &str,
    actor: &str,
    service: bool,
) -> Result<()> {
    let inserted = sqlx::query(
        "INSERT INTO organization_memberships(organization_id,user_id,role)
 SELECT o.id,u.id,? FROM organizations o JOIN users u ON u.id=? AND u.service=? AND u.disabled_at IS NULL
 WHERE o.id=? AND o.state='active'",
    )
    .bind(role)
    .bind(user)
    .bind(service)
    .bind(id)
    .execute(&mut *db)
    .await
    .map_err(conflict)?;
    if inserted.rows_affected() != 1 {
        return Err(BAD);
    }
    record(
        db,
        actor,
        id,
        "add",
        Value::Null,
        json!({"user_id":user,"role":role}),
    )
    .await
}

async fn update(
    pool: &SqlitePool,
    c: Claims,
    (id, user): (String, String),
    role: Option<String>,
) -> Result<StatusCode> {
    let mut tx = write(pool).await?;
    manage(&mut tx, &c, &id).await?;
    let old: String = sqlx::query_scalar(
        "SELECT role FROM organization_memberships WHERE organization_id=? AND user_id=?",
    )
    .bind(&id)
    .bind(&user)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ERROR)?
    .ok_or(MISSING)?;
    if old == "admin" && role.as_deref() != Some("admin") {
        // Only accounts that can sign in keep an organization managed.
        let last: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id=?2 AND service=0) AND NOT EXISTS(
 SELECT 1 FROM organization_memberships m JOIN users u ON u.id=m.user_id
 WHERE m.organization_id=?1 AND m.user_id<>?2 AND m.role='admin' AND u.service=0 AND u.disabled_at IS NULL)",
        )
        .bind(&id)
        .bind(&user)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ERROR)?;
        if last {
            return Err(CONFLICT);
        }
    }
    let (action, after) = if let Some(role) = role {
        valid_role(&role)?;
        sqlx::query(
            "UPDATE organization_memberships SET role=? WHERE organization_id=? AND user_id=?",
        )
        .bind(&role)
        .bind(&id)
        .bind(&user)
        .execute(&mut *tx)
        .await
        .map_err(|_| ERROR)?;
        ("role", json!({"user_id":user,"role":role}))
    } else {
        let scope = Scope::Membership {
            organization: &id,
            user: &user,
        };
        revoke(&mut tx, &c.sub, "revoke", scope)
            .await
            .map_err(|_| ERROR)?;
        sqlx::query("DELETE FROM organization_memberships WHERE organization_id=? AND user_id=?")
            .bind(&id)
            .bind(&user)
            .execute(&mut *tx)
            .await
            .map_err(|_| ERROR)?;
        ("remove", Value::Null)
    };
    record(
        &mut tx,
        &c.sub,
        &id,
        action,
        json!({"user_id":user,"role":old}),
        after,
    )
    .await?;
    finish(tx).await
}

pub(crate) async fn change_role(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(ids): Path<(String, String)>,
    Json(input): Json<Role>,
) -> Result<StatusCode> {
    update(&s.db_pool, c, ids, Some(input.role)).await
}
pub(crate) async fn remove_member(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(ids): Path<(String, String)>,
) -> Result<StatusCode> {
    update(&s.db_pool, c, ids, None).await
}

pub(crate) async fn mine(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
) -> Result<Json<Value>> {
    let mut tx = s.db_pool.begin().await.map_err(|_| ERROR)?;
    let username:String=sqlx::query_scalar("SELECT username FROM users WHERE id=? AND password_changed_at<=? AND must_change_password=0")
 .bind(&c.sub).bind(c.password_changed_at).fetch_optional(&mut *tx).await.map_err(|_|ERROR)?.ok_or(StatusCode::UNAUTHORIZED)?;
    let memberships=sqlx::query_as::<_,Membership>("SELECT o.id,o.name,o.state,m.role FROM organization_memberships m
 JOIN organizations o ON o.id=m.organization_id WHERE m.user_id=? AND o.state='active' ORDER BY o.comparison_name")
 .bind(&c.sub).fetch_all(&mut *tx).await.map_err(|_|ERROR)?;
    let invites=sqlx::query_as::<_,PersonalInvite>("SELECT i.id,o.name,i.role,i.expires_at FROM organization_invitations i
 JOIN organizations o ON o.id=i.organization_id WHERE i.email=? AND i.expires_at>unixepoch() AND o.state='active'")
 .bind(username).fetch_all(&mut *tx).await.map_err(|_|ERROR)?;
    Ok(Json(
        json!({"memberships":memberships,"invitations":invites}),
    ))
}

async fn expire(tx: &mut Tx, id: &str) -> Result<()> {
    let expired:Vec<String>=sqlx::query_scalar("DELETE FROM organization_invitations WHERE organization_id=? AND expires_at<=unixepoch() RETURNING id")
 .bind(id).fetch_all(&mut **tx).await.map_err(|_|ERROR)?;
    for key in expired {
        record(tx, "system", id, "expired", json!({"id":key}), Value::Null).await?;
    }
    Ok(())
}

pub(crate) async fn invite(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(id): Path<String>,
    Json(input): Json<Invite>,
) -> Result<StatusCode> {
    valid_role(&input.role)?;
    crate::auth::email::validate_email(&input.email).map_err(|_| BAD)?;
    let mut tx = write(&s.db_pool).await?;
    manage(&mut tx, &c, &id).await?;
    expire(&mut tx, &id).await?;
    let code = crate::auth::generate_random_token(32);
    let key = Uuid::new_v4().to_string();
    let inserted=sqlx::query("INSERT INTO organization_invitations(id,organization_id,email,role,expires_at,token_hash)
 SELECT ?,?,?,?,unixepoch()+604800,? WHERE (SELECT count(*) FROM organization_invitations WHERE organization_id=?)<20")
 .bind(&key).bind(&id).bind(&input.email).bind(&input.role).bind(Sha256::digest(code.as_bytes()).to_vec())
 .bind(&id).execute(&mut *tx).await.map_err(conflict)?;
    if inserted.rows_affected() != 1 {
        return Err(CONFLICT);
    }
    record(
        &mut tx,
        &c.sub,
        &id,
        "invite",
        Value::Null,
        json!({"id":key,"role":input.role}),
    )
    .await?;
    finish(tx).await?;
    tokio::spawn(async move {
        use crate::notifications::{
            load_settings, MailMessage, MailTransport, SmtpCredentials, SmtpMailTransport,
        };
        let credentials = SmtpCredentials::from_env();
        let Ok(settings) = load_settings(&crate::db::settings::SettingsStorage::new(
            s.db_pool.clone(),
        ))
        .await
        else {
            return;
        };
        if !crate::notifications::config::invitation_delivery_enabled(&settings, &credentials) {
            return;
        }
        let transport = SmtpMailTransport::new(s.db_pool, credentials);
        let _=transport.send(&MailMessage{
 to:vec![input.email],subject:"llmlb organization invitation".into(),
 body:format!("Sign in to your llmlb dashboard and open Organizations to review your invitation. If you have no account, choose Accept invitation at sign-in and enter this single-use code within 7 days:\n{code}")
 }).await;
    });
    Ok(StatusCode::CREATED)
}

pub(crate) async fn cancel(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path((id, key)): Path<(String, String)>,
) -> Result<StatusCode> {
    let mut tx = write(&s.db_pool).await?;
    manage(&mut tx, &c, &id).await?;
    let changed=sqlx::query("DELETE FROM organization_invitations WHERE id=? AND organization_id=? AND expires_at>unixepoch()")
 .bind(&key).bind(&id).execute(&mut *tx).await.map_err(|_|ERROR)?;
    if changed.rows_affected() != 1 {
        return Err(MISSING);
    }
    record(
        &mut tx,
        &c.sub,
        &id,
        "cancel",
        json!({"id":key}),
        Value::Null,
    )
    .await?;
    finish(tx).await
}

async fn consume(mut tx: Tx, key: String, user: String) -> Result<StatusCode> {
    let (id, role): (String, String) = sqlx::query_as(
        "DELETE FROM organization_invitations WHERE id=? AND expires_at>unixepoch()
 AND email=(SELECT username FROM users WHERE id=?) RETURNING organization_id,role",
    )
    .bind(&key)
    .bind(&user)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ERROR)?
    .ok_or(MISSING)?;
    add_member(&mut tx, &id, &user, &role, &user).await?;
    record(
        &mut tx,
        &user,
        &id,
        "accept",
        json!({"id":key}),
        json!({"user_id":user,"role":role}),
    )
    .await?;
    finish(tx).await
}

pub(crate) async fn accept(
    State(s): State<AppState>,
    Extension(c): Extension<Claims>,
    Path(key): Path<String>,
) -> Result<StatusCode> {
    let mut tx = write(&s.db_pool).await?;
    let current:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND password_changed_at<=? AND must_change_password=0)")
 .bind(&c.sub).bind(c.password_changed_at).fetch_one(&mut *tx).await.map_err(|_|ERROR)?;
    if !current {
        return Err(StatusCode::UNAUTHORIZED);
    }
    consume(tx, key, c.sub).await
}

pub(crate) async fn join(State(s): State<AppState>, Json(input): Json<Join>) -> Result<StatusCode> {
    let digest = Sha256::digest(input.code.as_bytes()).to_vec();
    let (key,email):(String,String)=sqlx::query_as("SELECT id,email FROM organization_invitations WHERE token_hash=? AND expires_at>unixepoch()")
 .bind(digest).fetch_optional(&s.db_pool).await.map_err(|_|ERROR)?.ok_or(BAD)?;
    crate::auth::password::validate_password(&input.password).map_err(|_| BAD)?;
    let hash =
        tokio::task::spawn_blocking(move || crate::auth::password::hash_password(&input.password))
            .await
            .map_err(|_| ERROR)?
            .map_err(|_| ERROR)?;
    let mut tx = write(&s.db_pool).await?;
    sqlx::query("DELETE FROM registration_requests WHERE username=?")
        .bind(&email)
        .execute(&mut *tx)
        .await
        .map_err(|_| ERROR)?;
    let user = Uuid::new_v4();
    crate::db::users::insert(&mut *tx, user, &email, &hash, UserRole::Viewer, false, None)
        .await
        .map_err(|_| CONFLICT)?;
    consume(tx, key, user.to_string()).await
}
