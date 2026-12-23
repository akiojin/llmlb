//! Global administrator operations for organizations.
mod membership;
use crate::{
    common::{
        auth::{Claims, UserRole},
        error::LbError,
    },
    AppState,
};
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Extension, Json,
};
use icu_properties::{
    props::{DefaultIgnorableCodePoint, GeneralCategory},
    CodePointMapData, CodePointSetData,
};
pub(crate) use membership::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Sqlite, SqlitePool, Transaction};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;
const BAD: StatusCode = StatusCode::BAD_REQUEST;
const ERROR: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Create {
    name: String,
    administrators: Vec<Administrator>,
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Administrator {
    Existing { user_id: Uuid },
    New { username: String },
}

#[derive(Serialize, sqlx::FromRow)]
struct Organization {
    id: String,
    name: String,
    state: String,
    capacity_supported: bool,
}

pub(super) fn names(raw: &str) -> Result<(&str, String)> {
    // Q-T2-05: provisional set. Check the original input before trimming.
    let ignorable = CodePointSetData::new::<DefaultIgnorableCodePoint>();
    let categories = CodePointMapData::<GeneralCategory>::new();
    if raw.chars().any(|c| {
        ignorable.contains(c)
            || matches!(
                categories.get(c),
                GeneralCategory::Control
                    | GeneralCategory::Format
                    | GeneralCategory::LineSeparator
                    | GeneralCategory::ParagraphSeparator
            )
    }) {
        return Err(BAD);
    }
    let saved = raw.trim();
    if !(1..=128).contains(&saved.chars().count()) {
        return Err(BAD);
    }
    let normalized = icu_normalizer::ComposingNormalizer::new_nfkc().normalize(raw);
    let folded = icu_casemap::CaseMapper::new().fold_string(&normalized);
    let key = folded.trim();
    if key.is_empty() {
        return Err(BAD);
    }
    Ok((saved, key.to_owned()))
}

pub(super) async fn authorize(tx: &mut Transaction<'_, Sqlite>, claims: &Claims) -> Result<()> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users
         WHERE id=? AND role='admin' AND disabled_at IS NULL
         AND must_change_password=0 AND password_changed_at<=?)",
    )
    .bind(&claims.sub)
    .bind(claims.password_changed_at)
    .fetch_one(&mut **tx)
    .await
    .map_err(|_| ERROR)?;
    if !allowed {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

async fn read(pool: &SqlitePool, claims: &Claims) -> Result<Transaction<'static, Sqlite>> {
    let mut tx = pool.begin().await.map_err(|_| ERROR)?;
    authorize(&mut tx, claims).await?;
    Ok(tx)
}

pub(super) async fn list(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Result<Json<Value>> {
    let mut tx = read(&state.db_pool, &claims).await?;
    let organizations = sqlx::query_as::<_, Organization>(
        "SELECT id,name,state,0 AS capacity_supported FROM organizations ORDER BY comparison_name",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ERROR)?;
    Ok(Json(
        json!({"organizations":organizations,"capacity_supported":false}),
    ))
}

pub(super) async fn detail(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    let mut tx = read(&state.db_pool, &claims).await?;
    let organization = sqlx::query_as::<_, Organization>(
        "SELECT id,name,state,0 AS capacity_supported FROM organizations WHERE id=?",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let admins: Vec<String> = sqlx::query_scalar(
        "SELECT user_id FROM organization_memberships
         WHERE organization_id=? AND role='admin' ORDER BY user_id",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| ERROR)?;
    Ok(Json(
        json!({"organization":organization,"administrator_ids":admins}),
    ))
}

struct Prepared {
    id: Uuid,
    account: Option<(String, String)>,
}

pub(super) async fn create(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(input): Json<Create>,
) -> Result<impl IntoResponse> {
    let pool = &state.db_pool;
    // Do not spend time hashing for a stale administrator or hold the SQLite writer lock while hashing.
    read(pool, &claims)
        .await?
        .commit()
        .await
        .map_err(|_| ERROR)?;
    let (name, key) = names(&input.name)?;
    if input.administrators.is_empty() {
        return Err(BAD);
    }
    let mut admins = Vec::new();
    let mut passwords = Vec::new();
    for admin in input.administrators {
        match admin {
            Administrator::Existing { user_id } => admins.push(Prepared {
                id: user_id,
                account: None,
            }),
            Administrator::New { username } => {
                crate::auth::email::validate_email(&username).map_err(|_| BAD)?;
                let id = Uuid::new_v4();
                let (password, hash) = tokio::task::spawn_blocking(|| {
                    let password = crate::auth::generate_random_token(16);
                    let hash = crate::auth::password::hash_password(&password)?;
                    Ok::<_, LbError>((password, hash))
                })
                .await
                .map_err(|_| ERROR)?
                .map_err(|_| ERROR)?;
                passwords.push(json!({"user_id":id,"generated_password":password}));
                admins.push(Prepared {
                    id,
                    account: Some((username, hash)),
                });
            }
        }
    }
    // Serialize with role changes and competing creates, including across connections.
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| ERROR)?;
    authorize(&mut tx, &claims).await?;
    let organization = Organization {
        id: Uuid::new_v4().to_string(),
        name: name.to_owned(),
        state: "active".into(),
        capacity_supported: false,
    };
    sqlx::query("INSERT INTO organizations(id,name,comparison_name,state) VALUES(?,?,?,'active')")
        .bind(&organization.id)
        .bind(name)
        .bind(key)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation())
            {
                StatusCode::CONFLICT
            } else {
                ERROR
            }
        })?;
    let mut ids = Vec::new();
    for admin in admins {
        if let Some((username, hash)) = admin.account {
            crate::db::users::insert(
                &mut *tx,
                admin.id,
                &username,
                &hash,
                UserRole::Viewer,
                true,
                None,
            )
            .await
            .map_err(|e| match e {
                LbError::Conflict(_) => StatusCode::CONFLICT,
                _ => ERROR,
            })?;
        }
        let result = sqlx::query(
            "INSERT INTO organization_memberships(organization_id,user_id,role)
             SELECT ?,id,'admin' FROM users WHERE id=? AND service=0 AND disabled_at IS NULL",
        )
        .bind(&organization.id)
        .bind(admin.id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation())
            {
                BAD
            } else {
                ERROR
            }
        })?;
        if result.rows_affected() != 1 {
            return Err(BAD);
        }
        ids.push(admin.id);
    }
    ids.sort();
    let snapshot = json!({"organization":organization,"administrator_ids":ids});
    sqlx::query(
        "INSERT INTO organization_events
         (occurred_at,actor_id,organization_id,action,before_json,after_json)
         VALUES(?,?,?,'create',NULL,?)",
    )
    .bind(chrono::Utc::now().to_rfc3339())
    .bind(&claims.sub)
    .bind(&organization.id)
    .bind(snapshot.to_string())
    .execute(&mut *tx)
    .await
    .map_err(|_| ERROR)?;
    authorize(&mut tx, &claims).await?;
    tx.commit().await.map_err(|_| ERROR)?;
    let mut response = snapshot;
    if !passwords.is_empty() {
        response["initial_passwords"] = Value::Array(passwords);
    }
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(response),
    ))
}

#[cfg(test)]
mod organization_create {
    use super::*;
    #[test]
    fn comparison_and_storage() {
        assert_eq!(
            names("　Ａß　支店 ").unwrap(),
            ("Ａß　支店", "ass 支店".into())
        );
        assert_eq!(names("Straße").unwrap().1, names("STRASSE").unwrap().1);
        assert_eq!(
            names("東京　支店").unwrap().1,
            names("東京 支店").unwrap().1
        );
        assert_ne!(
            names("東京  支店").unwrap().1,
            names("東京 支店").unwrap().1
        );
        assert!(names("　 ").is_err());
        assert!(names(&"𠮷".repeat(128)).is_ok());
        assert!(names(&"𠮷".repeat(129)).is_err());
    }
    #[test]
    #[ignore = "Q-T2-05 provisional input policy"]
    fn provisional_input() {
        for c in [
            '\t',
            '\n',
            '\u{200b}',
            '\u{2028}',
            '\u{2029}',
            '\u{fe0f}',
            '\u{e0100}',
        ] {
            for s in [format!("{c}A"), format!("A{c}B"), format!("A{c}")] {
                assert!(names(&s).is_err());
            }
        }
    }
}
