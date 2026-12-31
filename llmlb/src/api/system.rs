//! System API (self-update status / apply / schedule).

use crate::common::auth::{Claims, UserRole};
use crate::common::error::LbError;
use crate::AppState;
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use chrono::{DateTime, Local, LocalResult, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::error::AppError;

#[derive(Debug, Serialize)]
struct SystemInfoResponse {
    version: String,
    pid: u32,
    in_flight: usize,
    #[serde(serialize_with = "serialize_public_update")]
    update: crate::update::UpdateState,
    schedule: Option<crate::update::schedule::UpdateSchedule>,
    rollback_available: bool,
}

// GET /api/system は認証不要。配布物の種類は知らせ、端末固有のパスは返さない。
fn serialize_public_update<S: serde::Serializer>(
    update: &crate::update::UpdateState,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use crate::update::{PayloadKind, PayloadState, UpdateState};
    let mut public = update.clone();
    if let UpdateState::Available {
        payload: PayloadState::Ready { kind },
        ..
    } = &mut public
    {
        match kind {
            PayloadKind::Portable { binary_path } => binary_path.clear(),
            PayloadKind::Installer { installer_path, .. } => installer_path.clear(),
        }
    }
    public.serialize(serializer)
}

#[derive(Debug, Serialize)]
struct CheckUpdateResponse {
    update: crate::update::UpdateState,
}

#[derive(Debug, Serialize)]
struct ApplyUpdateResponse {
    queued: bool,
    mode: &'static str,
}

#[derive(Debug, Serialize)]
struct ForceApplyUpdateResponse {
    queued: bool,
    mode: &'static str,
    dropped_in_flight: usize,
}

/// GET /api/version
///
/// 認証不要。ビルド時のバージョン文字列を返す。
pub async fn get_version() -> Response {
    Json(json!({ "version": env!("CARGO_PKG_VERSION") })).into_response()
}

/// GET /api/system
pub async fn get_system(State(state): State<AppState>) -> Response {
    let update = state.lifecycle.update_manager.state().await;
    let in_flight = state.lifecycle.inference_gate.in_flight();
    let schedule = state.lifecycle.update_manager.get_schedule().ok().flatten();
    let rollback_available = state.lifecycle.update_manager.rollback_available();
    Json(SystemInfoResponse {
        version: env!("CARGO_PKG_VERSION").to_string(),
        pid: std::process::id(),
        in_flight,
        update,
        schedule,
        rollback_available,
    })
    .into_response()
}

/// GET /api/system/update/history
///
/// Durable helper diagnostics are restricted to administrators.
pub async fn get_update_history(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }
    Json(json!({ "history": state.lifecycle.update_manager.get_history() })).into_response()
}

/// POST /api/system/update/check
///
/// Check for updates (GitHub API only, no download).
/// Rate-limited to once per 60 seconds.
///
/// Admin only (JWT middleware applied in create_app).
pub async fn check_update(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }

    // Rate limit: reject if checked within the last 60 seconds.
    if state
        .lifecycle
        .update_manager
        .is_manual_check_rate_limited()
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": {
                    "message": "Rate limited: please wait before checking again",
                    "type": "rate_limit",
                    "code": 429
                }
            })),
        )
            .into_response();
    }

    state.lifecycle.update_manager.record_manual_check();

    let selection = state.lifecycle.update_manager.selection();
    match state.lifecycle.update_manager.check_only(true).await {
        Ok(update) => {
            // If an update is available, start background download.
            if matches!(&update, crate::update::UpdateState::Available { .. }) {
                state.lifecycle.update_manager.download_background();
            }
            state
                .event_bus
                .publish(crate::events::DashboardEvent::UpdateStateChanged);
            (StatusCode::OK, Json(CheckUpdateResponse { update })).into_response()
        }
        Err(err) => {
            state
                .lifecycle
                .update_manager
                .record_check_failure(selection, err.to_string())
                .await;
            state
                .event_bus
                .publish(crate::events::DashboardEvent::UpdateStateChanged);
            AppError(LbError::Http(err.to_string())).into_response()
        }
    }
}

/// Request body for `POST /api/system/update/apply` and `/apply/force`.
#[derive(Debug, Default, Deserialize)]
pub struct ApplyUpdateRequest {
    /// The version the administrator approved. A release candidate must be named; without a
    /// name, the approval covers the stable release that is available now.
    version: Option<String>,
}

/// POST /api/system/update/apply
///
/// Admin only (JWT middleware applied in create_app).
pub async fn apply_update(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    body: Option<Json<ApplyUpdateRequest>>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }

    let version = body.unwrap_or_default().0.version;
    match state
        .lifecycle
        .update_manager
        .request_apply_normal(version)
        .await
    {
        Ok(queued) => (
            StatusCode::ACCEPTED,
            Json(ApplyUpdateResponse {
                queued,
                mode: "normal",
            }),
        )
            .into_response(),
        Err(err) => AppError(LbError::Conflict(format!("{err:#}"))).into_response(),
    }
}

/// POST /api/system/update/apply/force
///
/// Admin only (JWT middleware applied in create_app).
pub async fn apply_force_update(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    body: Option<Json<ApplyUpdateRequest>>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }

    let version = body.unwrap_or_default().0.version;
    match state
        .lifecycle
        .update_manager
        .request_apply_force(version)
        .await
    {
        Ok(dropped_in_flight) => (
            StatusCode::ACCEPTED,
            Json(ForceApplyUpdateResponse {
                queued: false,
                mode: "force",
                dropped_in_flight,
            }),
        )
            .into_response(),
        Err(err) => AppError(LbError::Conflict(format!("{err:#}"))).into_response(),
    }
}

/// Request body for `POST /api/system/update/schedule`.
#[derive(Debug, Deserialize)]
pub struct CreateScheduleRequest {
    mode: String,
    #[serde(default)]
    scheduled_at: Option<String>,
    /// The version the administrator approved. A release candidate must be named.
    version: Option<String>,
}

#[derive(Debug, Serialize)]
struct ScheduleResponse {
    schedule: crate::update::schedule::UpdateSchedule,
}

fn parse_scheduled_at(value: &str) -> Option<DateTime<Utc>> {
    // Accept RFC3339 values with timezone (e.g. "...Z", "...+09:00").
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(dt.with_timezone(&Utc));
    }

    // Also accept `datetime-local` values from the dashboard (no timezone).
    // They are interpreted in the server's local timezone.
    for format in [
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
    ] {
        let Ok(naive) = NaiveDateTime::parse_from_str(value, format) else {
            continue;
        };
        let local = match Local.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt,
            LocalResult::Ambiguous(dt, _) => dt,
            LocalResult::None => return None,
        };
        return Some(local.with_timezone(&Utc));
    }

    None
}

/// POST /api/system/update/schedule
///
/// Admin only.
pub async fn create_schedule(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateScheduleRequest>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }

    let mode = match body.mode.as_str() {
        "immediate" => crate::update::schedule::ScheduleMode::Immediate,
        "idle" => crate::update::schedule::ScheduleMode::Idle,
        "scheduled" => crate::update::schedule::ScheduleMode::Scheduled,
        _ => {
            return AppError(LbError::Http(format!("Invalid mode: {}", body.mode))).into_response();
        }
    };

    let scheduled_at = if let Some(at) = body.scheduled_at {
        match parse_scheduled_at(&at) {
            Some(dt) => Some(dt),
            None => {
                return AppError(LbError::Http("Invalid scheduled_at datetime".to_string()))
                    .into_response();
            }
        }
    } else {
        None
    };

    match state
        .lifecycle
        .update_manager
        .schedule_update(mode, scheduled_at, claims.sub, body.version.as_deref())
        .await
    {
        Ok(sched) => {
            state
                .event_bus
                .publish(crate::events::DashboardEvent::UpdateStateChanged);
            (
                StatusCode::CREATED,
                Json(ScheduleResponse { schedule: sched }),
            )
                .into_response()
        }
        Err(err) => AppError(LbError::Conflict(err.to_string())).into_response(),
    }
}

/// GET /api/system/update/schedule
///
/// Admin only.
pub async fn get_schedule(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }

    match state.lifecycle.update_manager.get_schedule() {
        Ok(Some(schedule)) => Json(json!({ "schedule": schedule })).into_response(),
        Ok(None) => Json(json!({ "schedule": null })).into_response(),
        Err(err) => AppError(LbError::Http(err.to_string())).into_response(),
    }
}

/// DELETE /api/system/update/schedule
///
/// Admin only.
pub async fn cancel_schedule(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }

    match state.lifecycle.update_manager.cancel_schedule().await {
        Ok(()) => {
            state
                .event_bus
                .publish(crate::events::DashboardEvent::UpdateStateChanged);
            Json(json!({ "cancelled": true })).into_response()
        }
        Err(err) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": { "message": err.to_string() } })),
        )
            .into_response(),
    }
}

/// POST /api/system/update/rollback
///
/// Admin only. Restores the previous version from `.bak` if available.
pub async fn rollback(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }

    match state.lifecycle.update_manager.request_rollback() {
        Ok(()) => {
            state
                .event_bus
                .publish(crate::events::DashboardEvent::UpdateStateChanged);
            (StatusCode::ACCEPTED, Json(json!({ "rolling_back": true }))).into_response()
        }
        Err(err) => AppError(LbError::Conflict(err.to_string())).into_response(),
    }
}

/// Request body for `PUT /api/system/update/channel`.
#[derive(Debug, Deserialize)]
pub struct SetUpdateChannelRequest {
    channel: crate::update::UpdateChannel,
}

/// GET /api/system/update/channel
///
/// Admin only.
pub async fn get_update_channel(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }
    Json(json!({ "channel": state.lifecycle.update_manager.channel() })).into_response()
}

/// PUT /api/system/update/channel
///
/// Admin only. Saves the channel with an audit record, then answers with the
/// result of a check on it.
pub async fn set_update_channel(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<SetUpdateChannelRequest>,
) -> Response {
    if claims.role != UserRole::Admin {
        return AppError(LbError::Authorization("Admin access required".to_string()))
            .into_response();
    }
    let manager = state.lifecycle.update_manager;
    let pool = state.db_pool;
    // A client that disconnects must not leave the switch half done or the new channel unchecked.
    let switch = tokio::spawn(async move {
        if manager
            .switch_channel(&pool, &claims.sub, body.channel)
            .await?
        {
            manager.check_after_switch().await;
        }
        Ok::<_, LbError>(manager.channel_and_state().await)
    });
    match switch.await {
        Ok(Ok((channel, update))) => {
            Json(json!({ "channel": channel, "update": update })).into_response()
        }
        Ok(Err(err)) => AppError(err).into_response(),
        Err(err) => AppError(LbError::Internal(format!(
            "Failed to switch the update channel: {err}"
        )))
        .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_scheduled_at;
    use chrono::{Local, LocalResult, NaiveDateTime, TimeZone, Utc};

    #[test]
    fn parse_scheduled_at_accepts_rfc3339() {
        let parsed = parse_scheduled_at("2026-02-23T12:34:56Z").expect("must parse RFC3339");
        let expected = Utc
            .with_ymd_and_hms(2026, 2, 23, 12, 34, 56)
            .single()
            .expect("valid datetime");
        assert_eq!(parsed, expected);
    }

    #[test]
    fn parse_scheduled_at_accepts_datetime_local_without_timezone() {
        let input = "2026-02-23T12:34";
        let parsed = parse_scheduled_at(input).expect("must parse datetime-local");

        let naive =
            NaiveDateTime::parse_from_str(input, "%Y-%m-%dT%H:%M").expect("valid naive datetime");
        let expected = match Local.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt.with_timezone(&Utc),
            LocalResult::Ambiguous(dt, _) => dt.with_timezone(&Utc),
            LocalResult::None => panic!("datetime must be representable in local timezone"),
        };
        assert_eq!(parsed, expected);
    }

    #[test]
    fn parse_scheduled_at_rejects_invalid_input() {
        assert!(parse_scheduled_at("not-a-date").is_none());
    }

    // --- parse_scheduled_at additional coverage ---

    #[test]
    fn parse_scheduled_at_accepts_rfc3339_with_positive_offset() {
        let parsed = parse_scheduled_at("2026-02-23T21:34:56+09:00").expect("must parse");
        let expected = Utc
            .with_ymd_and_hms(2026, 2, 23, 12, 34, 56)
            .single()
            .expect("valid datetime");
        assert_eq!(parsed, expected);
    }

    #[test]
    fn parse_scheduled_at_accepts_rfc3339_with_negative_offset() {
        let parsed = parse_scheduled_at("2026-02-23T07:34:56-05:00").expect("must parse");
        let expected = Utc
            .with_ymd_and_hms(2026, 2, 23, 12, 34, 56)
            .single()
            .expect("valid datetime");
        assert_eq!(parsed, expected);
    }

    #[test]
    fn parse_scheduled_at_accepts_datetime_local_with_seconds() {
        let input = "2026-02-23T12:34:56";
        let parsed = parse_scheduled_at(input).expect("must parse datetime-local with seconds");

        let naive = NaiveDateTime::parse_from_str(input, "%Y-%m-%dT%H:%M:%S")
            .expect("valid naive datetime");
        let expected = match Local.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt.with_timezone(&Utc),
            LocalResult::Ambiguous(dt, _) => dt.with_timezone(&Utc),
            LocalResult::None => panic!("datetime must be representable"),
        };
        assert_eq!(parsed, expected);
    }

    #[test]
    fn parse_scheduled_at_accepts_datetime_local_with_fractional_seconds() {
        let input = "2026-02-23T12:34:56.789";
        let parsed = parse_scheduled_at(input).expect("must parse fractional seconds");

        let naive = NaiveDateTime::parse_from_str(input, "%Y-%m-%dT%H:%M:%S%.f")
            .expect("valid naive datetime");
        let expected = match Local.from_local_datetime(&naive) {
            LocalResult::Single(dt) => dt.with_timezone(&Utc),
            LocalResult::Ambiguous(dt, _) => dt.with_timezone(&Utc),
            LocalResult::None => panic!("datetime must be representable"),
        };
        assert_eq!(parsed, expected);
    }

    #[test]
    fn parse_scheduled_at_rejects_empty_string() {
        assert!(parse_scheduled_at("").is_none());
    }

    #[test]
    fn parse_scheduled_at_rejects_date_only() {
        assert!(parse_scheduled_at("2026-02-23").is_none());
    }

    #[test]
    fn parse_scheduled_at_rejects_time_only() {
        assert!(parse_scheduled_at("12:34:56").is_none());
    }

    #[test]
    fn parse_scheduled_at_rejects_unix_timestamp() {
        assert!(parse_scheduled_at("1740000000").is_none());
    }

    #[test]
    fn parse_scheduled_at_rejects_partial_datetime() {
        assert!(parse_scheduled_at("2026-02-23T").is_none());
    }

    #[test]
    fn parse_scheduled_at_midnight_utc() {
        let parsed = parse_scheduled_at("2026-01-01T00:00:00Z").expect("must parse midnight");
        let expected = Utc
            .with_ymd_and_hms(2026, 1, 1, 0, 0, 0)
            .single()
            .expect("valid datetime");
        assert_eq!(parsed, expected);
    }

    #[test]
    fn parse_scheduled_at_end_of_day_utc() {
        let parsed = parse_scheduled_at("2026-12-31T23:59:59Z").expect("must parse end of day");
        let expected = Utc
            .with_ymd_and_hms(2026, 12, 31, 23, 59, 59)
            .single()
            .expect("valid datetime");
        assert_eq!(parsed, expected);
    }

    // --- CreateScheduleRequest deserialization tests ---

    #[test]
    fn create_schedule_request_deserialize_immediate() {
        let json = r#"{"mode": "immediate"}"#;
        let req: super::CreateScheduleRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.mode, "immediate");
        assert!(req.scheduled_at.is_none());
    }

    #[test]
    fn create_schedule_request_deserialize_scheduled_with_time() {
        let json = r#"{"mode": "scheduled", "scheduled_at": "2026-03-01T10:00:00Z"}"#;
        let req: super::CreateScheduleRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.mode, "scheduled");
        assert_eq!(req.scheduled_at.as_deref(), Some("2026-03-01T10:00:00Z"));
    }

    #[test]
    fn create_schedule_request_deserialize_idle() {
        let json = r#"{"mode": "idle"}"#;
        let req: super::CreateScheduleRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.mode, "idle");
    }

    #[test]
    fn create_schedule_request_scheduled_at_defaults_to_none() {
        let json = r#"{"mode": "immediate"}"#;
        let req: super::CreateScheduleRequest = serde_json::from_str(json).unwrap();
        assert!(req.scheduled_at.is_none());
    }

    #[test]
    fn create_schedule_request_rejects_missing_mode() {
        let json = r#"{}"#;
        let result = serde_json::from_str::<super::CreateScheduleRequest>(json);
        assert!(result.is_err());
    }

    #[test]
    fn create_schedule_request_rejects_non_string_mode() {
        let json = r#"{"mode": 123}"#;
        let result = serde_json::from_str::<super::CreateScheduleRequest>(json);
        assert!(result.is_err());
    }

    // --- Response struct serialization tests ---

    #[test]
    fn system_info_response_serializes_all_fields() {
        let resp = super::SystemInfoResponse {
            version: "1.0.0".to_string(),
            pid: 12345,
            in_flight: 3,
            update: crate::update::UpdateState::UpToDate { checked_at: None },
            schedule: None,
            rollback_available: false,
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["version"], "1.0.0");
        assert_eq!(json["pid"], 12345);
        assert_eq!(json["in_flight"], 3);
        assert_eq!(json["rollback_available"], false);
    }

    #[test]
    fn public_system_info_hides_local_payload_paths() {
        use crate::update::{InstallerKind, PayloadKind, PayloadState, UpdateState};
        for kind in [
            PayloadKind::Portable {
                binary_path: "/private/llmlb".into(),
            },
            PayloadKind::Installer {
                installer_path: "/private/update.pkg".into(),
                kind: InstallerKind::MacPkg,
            },
        ] {
            let resp = super::SystemInfoResponse {
                version: "6.7.0".into(),
                pid: 1,
                in_flight: 0,
                schedule: None,
                rollback_available: false,
                update: UpdateState::Available {
                    current: "6.7.0".into(),
                    latest: "6.8.0-rc.2".into(),
                    release_url: "https://example.test".into(),
                    portable_asset_url: None,
                    installer_asset_url: None,
                    checked_at: chrono::Utc::now(),
                    payload: PayloadState::Ready { kind },
                },
            };
            let json = serde_json::to_value(&resp).unwrap();
            assert_eq!(json["update"]["payload"]["payload"], "ready");
            assert!(!json.to_string().contains("/private/"));
        }
    }

    #[test]
    fn check_update_response_serializes() {
        let resp = super::CheckUpdateResponse {
            update: crate::update::UpdateState::UpToDate { checked_at: None },
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert!(json.get("update").is_some());
    }

    #[test]
    fn apply_update_response_serializes() {
        let resp = super::ApplyUpdateResponse {
            queued: true,
            mode: "normal",
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["queued"], true);
        assert_eq!(json["mode"], "normal");
    }

    #[test]
    fn force_apply_update_response_serializes() {
        let resp = super::ForceApplyUpdateResponse {
            queued: false,
            mode: "force",
            dropped_in_flight: 5,
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["queued"], false);
        assert_eq!(json["mode"], "force");
        assert_eq!(json["dropped_in_flight"], 5);
    }

    #[test]
    fn apply_update_response_mode_field_is_static_str() {
        let resp = super::ApplyUpdateResponse {
            queued: false,
            mode: "normal",
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"mode\":\"normal\""));
    }

    #[test]
    fn force_apply_update_response_dropped_zero() {
        let resp = super::ForceApplyUpdateResponse {
            queued: true,
            mode: "force",
            dropped_in_flight: 0,
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["dropped_in_flight"], 0);
    }

    // --- parse_scheduled_at consistency tests ---

    #[test]
    fn parse_scheduled_at_rfc3339_utc_equivalent() {
        let z_parsed = parse_scheduled_at("2026-06-15T08:30:00Z").unwrap();
        let offset_parsed = parse_scheduled_at("2026-06-15T08:30:00+00:00").unwrap();
        assert_eq!(z_parsed, offset_parsed);
    }

    #[test]
    fn parse_scheduled_at_rejects_whitespace() {
        assert!(parse_scheduled_at("  ").is_none());
    }

    #[test]
    fn parse_scheduled_at_rejects_random_chars() {
        assert!(parse_scheduled_at("abc123xyz").is_none());
    }
}
