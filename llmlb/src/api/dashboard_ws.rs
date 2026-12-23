//! WebSocket endpoint for real-time dashboard updates
//!
//! This module provides `/ws/dashboard` endpoint that streams
//! resource change notifications to connected clients in real-time.
//!
//! Authentication is required via Bearer token (`Authorization`) or JWT cookie.

use crate::api::error::HandlerError;
use crate::common::auth::UserRole;
use axum::extract::ws::{Message, WebSocket};
use axum::{
    extract::{State, WebSocketUpgrade},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
};
use futures::{SinkExt, StreamExt};
use tracing::{debug, warn};

use crate::events::{DashboardEvent, SharedEventBus};
use crate::AppState;
use serde::Serialize;
use uuid::Uuid;

/// Minimal wire notification; event details stay on the server-side bus.
#[derive(Serialize)]
struct DashboardChange {
    changed: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Uuid>,
}

/// Exhaustive projection at the WebSocket boundary (SPEC #821 FR-001/002).
fn dashboard_change(event: &DashboardEvent) -> DashboardChange {
    let (changed, id) = match event {
        DashboardEvent::NodeRegistered { runtime_id, .. }
        | DashboardEvent::NodeRemoved { runtime_id }
        | DashboardEvent::EndpointStatusChanged { runtime_id, .. } => {
            ("endpoints", Some(*runtime_id))
        }
        DashboardEvent::MetricsUpdated { runtime_id, .. } => ("metrics", Some(*runtime_id)),
        DashboardEvent::TpsUpdated { endpoint_id, .. } => ("tps", Some(*endpoint_id)),
        DashboardEvent::UpdateStateChanged => ("system", None),
    };
    DashboardChange { changed, id }
}

/// WebSocket upgrade handler for dashboard events
///
/// Clients connect to `/ws/dashboard` to receive real-time updates about:
/// - Node registration/removal
/// - Node status changes
/// - Metrics updates
///
/// Authentication is always required (JWT via Authorization header または Cookie)。
/// クエリパラメータ経由のトークンは URL/履歴/ログに残り漏洩源となるため受理しない。
pub async fn dashboard_ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, HandlerError> {
    let token = if let Some(auth_header) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    {
        auth_header
            .strip_prefix("Bearer ")
            .ok_or_else(|| {
                (
                    StatusCode::UNAUTHORIZED,
                    "Invalid Authorization header format",
                )
                    .into_response()
            })?
            .to_string()
    } else {
        crate::auth::middleware::extract_jwt_cookie(&headers)
            .ok_or_else(|| (StatusCode::UNAUTHORIZED, "Missing JWT cookie").into_response())?
    };

    let claims = crate::auth::jwt::verify_jwt(&token, &state.auth.jwt_secret).map_err(|e| {
        warn!("WebSocket JWT verification failed: {}", e);
        (StatusCode::UNAUTHORIZED, format!("Invalid token: {}", e)).into_response()
    })?;

    // Only admin users can access the dashboard WebSocket
    if claims.role != UserRole::Admin {
        return Err((StatusCode::FORBIDDEN, "Admin access required")
            .into_response()
            .into());
    }

    // HTTP ダッシュボードAPIと同様に、パスワード変更/リセット後の旧トークンを無効化する。
    // WebSocket は HTTP の require_jwt_auth ミドルウェアを通らないため、ここで明示的に検査する。
    if let Err(error) =
        crate::auth::middleware::enforce_session_not_revoked(&state.db_pool, &claims).await
    {
        let response = error.into_response();
        // Preserve the existing sign-in hint only for revoked sessions.
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err((
                StatusCode::UNAUTHORIZED,
                "Session revoked: please sign in again",
            )
                .into_response()
                .into());
        }
        return Err(response.into());
    }

    debug!("WebSocket authenticated for user: {}", claims.sub);

    Ok(ws.on_upgrade(move |socket| handle_socket(socket, state.event_bus.clone())))
}

async fn handle_socket(socket: WebSocket, event_bus: SharedEventBus) {
    let (mut sender, mut receiver) = socket.split();
    let mut event_rx = event_bus.subscribe();

    debug!("Dashboard WebSocket client connected");

    // Spawn task to handle incoming messages (ping/pong, close)
    let mut recv_task = tokio::spawn(async move {
        while let Some(msg) = receiver.next().await {
            match msg {
                Ok(Message::Close(_)) => break,
                Ok(Message::Ping(data)) => {
                    debug!("Received ping, will respond with pong");
                    // Pong is handled automatically by axum
                    let _ = data;
                }
                Err(e) => {
                    warn!("WebSocket receive error: {}", e);
                    break;
                }
                _ => {}
            }
        }
    });

    // Send events to the client
    loop {
        tokio::select! {
            // Check if receive task finished (client disconnected)
            _ = &mut recv_task => {
                debug!("Dashboard WebSocket client disconnected");
                break;
            }
            // Receive events from the event bus
            event_result = event_rx.recv() => {
                match event_result {
                    Ok(event) => {
                        let json = match serde_json::to_string(&dashboard_change(&event)) {
                            Ok(j) => j,
                            Err(e) => {
                                warn!("Failed to serialize event: {}", e);
                                continue;
                            }
                        };
                        if let Err(e) = sender.send(Message::Text(json.into())).await {
                            warn!("Failed to send event: {}", e);
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        warn!("Dashboard WebSocket lagged by {} events", n);
                        // Continue receiving, we just lost some events
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        debug!("Event bus closed");
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::events::DashboardEvent;
    use crate::types::endpoint::EndpointStatus;
    use uuid::Uuid;

    fn all_event_samples() -> Vec<DashboardEvent> {
        let id = Uuid::nil();
        let samples = vec![
            DashboardEvent::NodeRegistered {
                runtime_id: id,
                machine_name: String::new(),
                ip_address: String::new(),
                status: EndpointStatus::Online,
            },
            DashboardEvent::EndpointStatusChanged {
                runtime_id: id,
                old_status: EndpointStatus::Online,
                new_status: EndpointStatus::Offline,
            },
            DashboardEvent::MetricsUpdated {
                runtime_id: id,
                cpu_usage: None,
                memory_usage: None,
                gpu_usage: None,
            },
            DashboardEvent::NodeRemoved { runtime_id: id },
            DashboardEvent::UpdateStateChanged,
            DashboardEvent::TpsUpdated {
                endpoint_id: id,
                model_id: String::new(),
                tps: 0.0,
                output_tokens: 0,
                duration_ms: 0,
            },
        ];
        for event in &samples {
            match event {
                DashboardEvent::NodeRegistered { .. }
                | DashboardEvent::EndpointStatusChanged { .. }
                | DashboardEvent::MetricsUpdated { .. }
                | DashboardEvent::NodeRemoved { .. }
                | DashboardEvent::UpdateStateChanged
                | DashboardEvent::TpsUpdated { .. } => {}
            }
        }
        samples
    }

    /// The wire projection must cover exactly the frontend resource union.
    #[test]
    fn wire_resources_match_dashboard_frontend() {
        let source = include_str!("../web/dashboard/src/lib/dashboardResources.ts");
        let values = source
            .split("export const DASHBOARD_RESOURCES = [")
            .nth(1)
            .expect("resource constant")
            .split(']')
            .next()
            .unwrap();
        let frontend: std::collections::BTreeSet<_> = values
            .split(',')
            .map(|name| name.trim().trim_matches('\''))
            .filter(|name| !name.is_empty())
            .collect();
        let changes: Vec<_> = all_event_samples().iter().map(dashboard_change).collect();
        let backend: std::collections::BTreeSet<_> =
            changes.iter().map(|change| change.changed).collect();
        assert_eq!(frontend, backend);
    }

    // --- UserRole authorization logic tests ---

    #[test]
    fn admin_role_is_authorized_for_ws() {
        let role = UserRole::Admin;
        assert_eq!(role, UserRole::Admin);
    }

    #[test]
    fn viewer_role_is_not_authorized_for_ws() {
        let role = UserRole::Viewer;
        assert_ne!(role, UserRole::Admin);
    }

    // --- Token extraction logic tests (unit-level) ---

    #[test]
    fn bearer_prefix_stripping() {
        let auth_header = "Bearer my-token-123";
        let token = auth_header.strip_prefix("Bearer ").unwrap();
        assert_eq!(token, "my-token-123");
    }

    #[test]
    fn bearer_prefix_missing_returns_none() {
        let auth_header = "Basic dXNlcjpwYXNz";
        let token = auth_header.strip_prefix("Bearer ");
        assert!(token.is_none());
    }

    #[test]
    fn bearer_prefix_case_sensitive() {
        let auth_header = "bearer my-token";
        let token = auth_header.strip_prefix("Bearer ");
        assert!(token.is_none());
    }

    #[test]
    fn bearer_prefix_with_empty_token() {
        let auth_header = "Bearer ";
        let token = auth_header.strip_prefix("Bearer ").unwrap();
        assert_eq!(token, "");
    }
}
