use super::*;

#[tokio::test]
async fn record_check_failure_preserves_available_payload() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    let ready_payload = PayloadState::Ready {
        kind: PayloadKind::Portable {
            binary_path: "/tmp/llmlb-new".to_string(),
        },
    };

    {
        *manager.inner.state.write().await = available_state_with_payload(ready_payload.clone());
    }

    manager
        .record_check_failure(manager.selection(), "temporary network outage".to_string())
        .await;

    match manager.state().await {
        UpdateState::Available {
            latest, payload, ..
        } => {
            assert_eq!(latest, "4.5.1");
            assert_eq!(payload, ready_payload);
        }
        other => panic!("expected available state, got {other:?}"),
    }
}

#[tokio::test]
async fn record_check_failure_transitions_non_available_to_failed() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    {
        *manager.inner.state.write().await = UpdateState::UpToDate { checked_at: None };
    }

    manager
        .record_check_failure(manager.selection(), "check failed".to_string())
        .await;

    match manager.state().await {
        UpdateState::Failed {
            latest,
            release_url,
            message,
            ..
        } => {
            assert_eq!(latest, None);
            assert_eq!(release_url, None);
            assert_eq!(message, "check failed");
        }
        other => panic!("expected failed state, got {other:?}"),
    }
}

#[tokio::test]
async fn request_apply_normal_reports_not_queued_when_ready_and_idle() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready {
            kind: PayloadKind::Portable {
                binary_path: "/tmp/llmlb-new".to_string(),
            },
        });
    }

    let queued = manager.request_apply_normal(None).await.unwrap();
    assert!(!queued);
    assert_eq!(pending_mode(&manager), Some(ApplyRequestMode::Normal));
}

#[tokio::test]
async fn request_apply_normal_reports_queued_when_payload_not_ready() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    let queued = manager.request_apply_normal(None).await.unwrap();
    assert!(queued);
    assert_eq!(pending_mode(&manager), Some(ApplyRequestMode::Normal));
}

#[tokio::test]
async fn request_apply_force_requires_ready_payload() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    let err = manager
        .request_apply_force(None)
        .await
        .expect_err("force apply should fail when payload is not ready");
    assert!(err.to_string().contains("not ready"));
}

#[tokio::test]
async fn request_apply_force_promotes_pending_normal_request() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready {
            kind: PayloadKind::Portable {
                binary_path: "/tmp/llmlb-new".to_string(),
            },
        });
    }

    manager.request_apply(ApplyRequestMode::Normal, None);
    let dropped = manager
        .request_apply_force(None)
        .await
        .expect("force apply request should be accepted");
    assert_eq!(dropped, 0);
    assert_eq!(pending_mode(&manager), Some(ApplyRequestMode::Force));
}

// =======================================================================
// T212: レートリミット判定
// =======================================================================
#[tokio::test]
async fn rate_limit_rejects_within_60_seconds() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    // First call should succeed (not rate-limited).
    assert!(
        !manager.is_manual_check_rate_limited(),
        "first call should not be rate-limited"
    );
    manager.record_manual_check();

    // Immediate second call should be rate-limited.
    assert!(
        manager.is_manual_check_rate_limited(),
        "second call within 60s should be rate-limited"
    );
}

#[tokio::test]
async fn rate_limit_allows_after_cooldown() {
    use tokio::time;

    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .expect("create update manager");

    manager.record_manual_check();
    assert!(manager.is_manual_check_rate_limited());

    // Advance time past 60 seconds.
    time::pause();
    time::advance(Duration::from_secs(61)).await;

    assert!(
        !manager.is_manual_check_rate_limited(),
        "should allow check after 60s cooldown"
    );
}

// =======================================================================
// T250: ドレインタイムアウト — タイムアウト超過でキャンセル＋ゲート再開＋failed遷移
// =======================================================================
#[tokio::test]
async fn drain_timeout_cancels_and_transitions_to_failed() {
    use tokio::time;

    time::pause();

    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate.clone());

    // Set up available state with ready payload.
    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready {
            kind: PayloadKind::Portable {
                binary_path: "/tmp/llmlb-new".to_string(),
            },
        });
    }

    // Simulate an in-flight request that never completes.
    let _guard = gate.begin_for_test();

    // Start apply_flow in a task — it will try to drain.
    let mgr = manager.clone();
    let apply_task = tokio::spawn(async move {
        mgr.apply_flow(&mut mgr.approval(ApplyRequestMode::Normal, None))
            .await
    });

    // Let the drain start.
    time::advance(Duration::from_millis(100)).await;
    tokio::task::yield_now().await;

    // Verify we're in Draining state.
    let state = manager.state().await;
    assert!(
        matches!(state, UpdateState::Draining { .. }),
        "expected draining, got {state:?}"
    );

    // Advance time past the drain timeout (300s).
    time::advance(Duration::from_secs(301)).await;
    tokio::task::yield_now().await;

    // apply_flow should return an error.
    let result = apply_task.await.expect("task should complete");
    assert!(result.is_err(), "apply_flow should fail on drain timeout");
    let err_msg = result.unwrap_err().to_string();
    assert!(
        err_msg.contains("timed out"),
        "error should mention timeout: {err_msg}"
    );

    // State should be Failed.
    let state = manager.state().await;
    match &state {
        UpdateState::Failed { message, .. } => {
            assert!(
                message.contains("timed out"),
                "failed message should mention timeout: {message}"
            );
        }
        other => panic!("expected failed state, got {other:?}"),
    }

    // Gate should no longer be rejecting.
    assert!(
        !gate.is_rejecting(),
        "gate should stop rejecting after drain timeout"
    );
}

// T250 supplemental: drain that completes before timeout succeeds.
#[tokio::test]
async fn drain_completes_before_timeout() {
    use tokio::time;

    time::pause();

    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate.clone());

    // Set up available state with ready payload.
    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready {
            kind: PayloadKind::Portable {
                binary_path: "/tmp/llmlb-new".to_string(),
            },
        });
    }

    // Simulate an in-flight request.
    let guard = gate.begin_for_test();

    let mgr = manager.clone();
    let apply_task = tokio::spawn(async move {
        mgr.apply_flow(&mut mgr.approval(ApplyRequestMode::Normal, None))
            .await
    });

    // Let drain start.
    time::advance(Duration::from_millis(100)).await;
    tokio::task::yield_now().await;

    let UpdateState::Draining { requested_at, .. } = manager.state().await else {
        panic!("the update should wait for the request");
    };

    // Complete the request before timeout.
    drop(guard);
    time::advance(Duration::from_millis(100)).await;
    tokio::task::yield_now().await;

    // apply_flow will fail because it tries to spawn a real binary,
    // but it should NOT fail due to timeout.
    let result = apply_task.await.expect("task should complete");
    // The error (if any) should be about spawning, not timeout.
    if let Err(e) = &result {
        assert!(
            !e.to_string().contains("timed out"),
            "should not time out: {e}"
        );
    }

    // State should NOT be Failed due to timeout.
    let state = manager.state().await;
    assert!(
        !matches!(
            &state,
            UpdateState::Failed { message, .. } if message.contains("timed out")
        ),
        "should not be in timeout-failed state: {state:?}"
    );
    // 画面は、この時刻で状態の新旧と適用の待ち時間を決める
    assert!(
        matches!(&state, UpdateState::Applying { started_at, .. } if *started_at > requested_at),
        "applying should start after the drain: {state:?}"
    );
}

// =======================================================================
// UpdateManager: state transitions
// =======================================================================
#[tokio::test]
async fn update_manager_initial_state_is_up_to_date() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    match manager.state().await {
        UpdateState::UpToDate { checked_at } => {
            assert!(checked_at.is_none());
        }
        other => panic!("expected up_to_date, got {other:?}"),
    }
}

#[tokio::test]
async fn set_applying_state_updates_correctly() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    let started = Utc::now();
    manager
        .set_applying_state(
            "5.0.0",
            ApplyMethod::PortableReplace,
            ApplyPhase::Starting,
            started,
            None,
        )
        .await;

    match manager.state().await {
        UpdateState::Applying {
            latest,
            method,
            phase,
            timeout_at,
            ..
        } => {
            assert_eq!(latest, "5.0.0");
            assert_eq!(method, ApplyMethod::PortableReplace);
            assert_eq!(phase, ApplyPhase::Starting);
            assert!(timeout_at.is_none());
        }
        other => panic!("expected applying, got {other:?}"),
    }
}

#[tokio::test]
async fn set_payload_error_sets_error_on_available_state() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    manager
        .set_payload_error(manager.selection(), "4.5.1", "download timeout".to_string())
        .await;

    match manager.state().await {
        UpdateState::Available { payload, .. } => {
            assert_eq!(
                payload,
                PayloadState::Error {
                    message: "download timeout".to_string()
                }
            );
        }
        other => panic!("expected available with error payload, got {other:?}"),
    }
}

#[tokio::test]
async fn set_payload_error_noop_on_non_available_state() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    // State is UpToDate (default), set_payload_error should be a no-op
    manager
        .set_payload_error(manager.selection(), "4.5.1", "some error".to_string())
        .await;

    match manager.state().await {
        UpdateState::UpToDate { .. } => {} // unchanged
        other => panic!("expected up_to_date unchanged, got {other:?}"),
    }
}

// =======================================================================
// UpdateManager: require_ready_payload
// =======================================================================
#[tokio::test]
async fn require_ready_payload_returns_kind_when_ready() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    let expected_kind = PayloadKind::Portable {
        binary_path: "/tmp/new-llmlb".to_string(),
    };
    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready {
            kind: expected_kind.clone(),
        });
    }

    let kind = manager.require_ready_payload().await.unwrap();
    assert_eq!(kind, expected_kind);
}

#[tokio::test]
async fn require_ready_payload_errors_when_not_ready() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    let err = manager.require_ready_payload().await.unwrap_err();
    assert!(err.to_string().contains("not ready"));
}

#[tokio::test]
async fn require_ready_payload_errors_when_no_update() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    let err = manager.require_ready_payload().await.unwrap_err();
    assert!(err.to_string().contains("No update is available"));
}

// =======================================================================
// UpdateManager: validate_force_apply_request
// =======================================================================
#[tokio::test]
async fn validate_force_apply_rejects_draining_state() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    {
        *manager.inner.state.write().await = UpdateState::Draining {
            latest: "5.0.0".to_string(),
            in_flight: 3,
            requested_at: Utc::now(),
            timeout_at: Utc::now() + chrono::Duration::seconds(300),
        };
    }

    let err = manager
        .validate_force_apply_request(&manager.state().await)
        .unwrap_err();
    assert!(err.to_string().contains("already in progress"));
}

#[tokio::test]
async fn validate_force_apply_rejects_up_to_date() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    let err = manager
        .validate_force_apply_request(&manager.state().await)
        .unwrap_err();
    assert!(err.to_string().contains("No update is available"));
}

// =======================================================================
// UpdateManager: apply_cache
// =======================================================================
#[tokio::test]
async fn apply_cache_empty_version_stays_up_to_date() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    let cache = UpdateCacheFile {
        last_checked_at: Utc::now(),
        latest_version: Some("".to_string()),
        release_url: None,
        portable_asset_url: None,
        installer_asset_url: None,
    };
    manager
        .apply_cache(manager.selection(), cache)
        .await
        .unwrap();

    match manager.state().await {
        UpdateState::UpToDate { checked_at } => {
            assert!(checked_at.is_some());
        }
        other => panic!("expected up_to_date, got {other:?}"),
    }
}

#[tokio::test]
async fn apply_cache_none_version_stays_up_to_date() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    let cache = UpdateCacheFile {
        last_checked_at: Utc::now(),
        latest_version: None,
        release_url: None,
        portable_asset_url: None,
        installer_asset_url: None,
    };
    manager
        .apply_cache(manager.selection(), cache)
        .await
        .unwrap();

    assert!(matches!(
        manager.state().await,
        UpdateState::UpToDate { .. }
    ));
}

#[tokio::test]
async fn apply_cache_invalid_version_errors() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    let cache = UpdateCacheFile {
        last_checked_at: Utc::now(),
        latest_version: Some("not-semver".to_string()),
        release_url: None,
        portable_asset_url: None,
        installer_asset_url: None,
    };
    let err = manager.apply_cache(manager.selection(), cache).await;
    assert!(err.is_err());
}

// =======================================================================
// UpdateManager: a failed check while an update is in progress
// =======================================================================
#[tokio::test]
async fn a_failed_check_does_not_hide_a_drain() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    {
        *manager.inner.state.write().await = UpdateState::Draining {
            latest: "5.0.0".to_string(),
            in_flight: 2,
            requested_at: Utc::now(),
            timeout_at: Utc::now() + chrono::Duration::seconds(300),
        };
    }

    manager
        .record_check_failure(manager.selection(), "error during drain".to_string())
        .await;

    let state = manager.state().await;
    assert!(matches!(state, UpdateState::Draining { .. }), "{state:?}");
}

#[tokio::test]
async fn a_failed_check_does_not_hide_an_update() {
    let manager = UpdateManager::new(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
    )
    .unwrap();

    {
        *manager.inner.state.write().await = UpdateState::Applying {
            latest: "5.0.0".to_string(),
            method: ApplyMethod::PortableReplace,
            phase: ApplyPhase::Starting,
            phase_message: "test".to_string(),
            started_at: Utc::now(),
            timeout_at: None,
        };
    }

    manager
        .record_check_failure(manager.selection(), "error during apply".to_string())
        .await;

    let state = manager.state().await;
    assert!(matches!(state, UpdateState::Applying { .. }), "{state:?}");
}

// =======================================================================
// UpdateManager: start_background_tasks is idempotent
// =======================================================================
#[tokio::test]
async fn start_background_tasks_is_idempotent() {
    let (manager, _tmp) = test_manager_with_gate(InferenceGate::default());

    // First call should not panic
    manager.start_background_tasks();
    // Second call should be a no-op (idempotent)
    manager.start_background_tasks();
    // Just verify it doesn't panic or deadlock
    assert!(manager.inner.started.load(Ordering::SeqCst));
}

// =======================================================================
// UpdateManager: history roundtrip
// =======================================================================
#[test]
fn record_and_get_history() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    assert!(manager.get_history().is_empty());

    manager.record_history(history::HistoryEntry {
        kind: history::HistoryEventKind::Applied,
        version: "5.0.0".to_string(),
        message: Some("applied successfully".to_string()),
        timestamp: Utc::now(),
    });

    let h = manager.get_history();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].version, "5.0.0");
}

// =======================================================================
// UpdateManager: new_with_data_dir isolation
// =======================================================================
#[test]
fn new_with_data_dir_uses_temp_dir() {
    let dir = tempfile::tempdir().unwrap();
    let manager = UpdateManager::new_with_data_dir(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
        dir.path(),
    )
    .unwrap();

    assert!(manager.inner.cache_path.starts_with(dir.path()));
    assert!(manager.inner.updates_dir.starts_with(dir.path()));
}

#[tokio::test]
async fn check_only_github_error_cache_fallback() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mock_server = MockServer::start().await;

    // GitHub API が 429 を返すようモック
    Mock::given(method("GET"))
        .and(path("/repos/test-owner/test-repo/releases/latest"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&mock_server)
        .await;

    let tmp = tempfile::tempdir().expect("create temp dir");
    let manager = UpdateManager::new_with_data_dir_and_config(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
        tmp.path(),
        Some(mock_server.uri()),
    )
    .expect("create update manager");

    // --- ケース1: キャッシュなし → エラーが返る ---
    assert!(
        !manager.inner.cache_path.exists(),
        "cache should not exist in fresh temp dir"
    );
    let result = manager.check_only(true).await;
    assert!(
        result.is_err(),
        "check_only should fail when no cache and GitHub returns 429"
    );

    // --- ケース2: キャッシュあり → フォールバックで成功 ---
    save_cache(
        &manager.inner.cache_path,
        UpdateCacheFile {
            last_checked_at: Utc::now(),
            latest_version: Some("99.0.0".to_string()),
            release_url: Some(
                "https://github.com/test-owner/test-repo/releases/tag/v99.0.0".to_string(),
            ),
            portable_asset_url: Some("https://example.com/portable.tar.gz".to_string()),
            installer_asset_url: None,
        },
    )
    .expect("save cache");

    // force=true でもキャッシュフォールバックすべき
    let state = manager
        .check_only(true)
        .await
        .expect("check_only should succeed via cache fallback");

    match &state {
        UpdateState::Available { latest, .. } => {
            assert_eq!(latest, "99.0.0");
        }
        other => panic!("expected Available from cache fallback, got {other:?}"),
    }

    // --- ケース3: 既にAvailable(payload=Ready)なら状態を保持 ---
    {
        let mut st = manager.inner.state.write().await;
        *st = UpdateState::Available {
            current: "5.0.0".to_string(),
            latest: "99.0.0".to_string(),
            release_url: "https://example.com/release".to_string(),
            portable_asset_url: Some("https://example.com/portable.tar.gz".to_string()),
            installer_asset_url: None,
            payload: PayloadState::Ready {
                kind: PayloadKind::Portable {
                    binary_path: "/tmp/llmlb-new".to_string(),
                },
            },
            checked_at: Utc::now(),
        };
    }

    let state = manager
        .check_only(true)
        .await
        .expect("check_only should preserve existing Available state");

    match &state {
        UpdateState::Available { payload, .. } => {
            assert!(
                matches!(payload, PayloadState::Ready { .. }),
                "payload should remain Ready, got {payload:?}"
            );
        }
        other => panic!("expected Available with Ready payload, got {other:?}"),
    }
}

/// Regression test: `check_and_maybe_download` must not deadlock by holding
/// the state write guard across the `ensure_payload_ready().await` call.
///
/// Before the fix, the write guard in `check_and_maybe_download` was not
/// dropped before calling `ensure_payload_ready`, which tried to acquire a
/// read lock on the same `RwLock` — causing an irrecoverable deadlock.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn check_and_maybe_download_does_not_deadlock() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mock_server = MockServer::start().await;

    // Return a release with a version higher than current.
    let release_json = serde_json::json!({
        "tag_name": "v99.0.0",
        "html_url": "https://github.com/test-owner/test-repo/releases/tag/v99.0.0",
        "assets": []
    });
    Mock::given(method("GET"))
        .and(path("/repos/akiojin/llmlb/releases/latest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&release_json))
        .mount(&mock_server)
        .await;

    let tmp = tempfile::tempdir().expect("create temp dir");
    let manager = UpdateManager::new_with_data_dir_and_config(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
        tmp.path(),
        Some(mock_server.uri()),
    )
    .expect("create update manager");

    // check_and_maybe_download with force=true triggers the code path
    // that previously deadlocked. Use a timeout to detect deadlocks.
    let result = tokio::time::timeout(
        Duration::from_secs(10),
        manager.check_and_maybe_download(true),
    )
    .await;

    assert!(
        result.is_ok(),
        "check_and_maybe_download should not deadlock (timed out)"
    );

    // Verify we can still read state (would hang if write lock is held).
    let state = tokio::time::timeout(Duration::from_secs(2), manager.state())
        .await
        .expect("state() should not deadlock");

    match &state {
        UpdateState::Available { latest, .. } => {
            assert_eq!(latest, "99.0.0");
        }
        other => panic!("expected Available state, got {other:?}"),
    }
}

#[test]
fn local_tray_apply_preserves_interactive_origin_and_force_priority() {
    let (manager, _dir) = test_manager_with_gate(InferenceGate::default());
    manager.request_apply_interactive(None);
    assert_eq!(
        pending_mode(&manager),
        Some(ApplyRequestMode::InteractiveNormal)
    );
    manager.request_apply(ApplyRequestMode::Force, None);
    manager.request_apply_interactive(None);
    assert_eq!(pending_mode(&manager), Some(ApplyRequestMode::Force));
}

#[tokio::test]
async fn apply_failure_persists_reason_and_keeps_server_available() {
    let (manager, _dir) = test_manager_with_gate(InferenceGate::default());
    *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready {
        kind: PayloadKind::Portable {
            binary_path: "new.exe".into(),
        },
    });
    manager.inner.gate.start_rejecting();
    let error = anyhow::anyhow!("access denied").context("Failed to stage Windows update helper");
    manager
        .record_request_failure(&manager.approval(ApplyRequestMode::Normal, None), &error)
        .await;
    assert!(!manager.inner.gate.is_rejecting());
    assert!(!manager.inner.shutdown.is_shutdown_requested());
    assert!(matches!(manager.state().await, UpdateState::Failed { .. }));
    let entries = manager.get_history();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].version, "4.5.1");
    assert_eq!(entries[0].kind, history::HistoryEventKind::Failed);
    assert!(entries[0]
        .message
        .as_deref()
        .unwrap()
        .contains("access denied"));
}

#[tokio::test]
async fn apply_failure_preserves_version_already_recorded_by_drain_timeout() {
    let (manager, _dir) = test_manager_with_gate(InferenceGate::default());
    *manager.inner.state.write().await = UpdateState::Failed {
        latest: Some("6.3.9".into()),
        release_url: Some("https://example.test/release".into()),
        message: "Drain timed out".into(),
        failed_at: Utc::now(),
    };
    manager
        .record_request_failure(
            &manager.approval(ApplyRequestMode::Normal, None),
            &anyhow::anyhow!("Drain timed out"),
        )
        .await;
    assert_eq!(manager.get_history()[0].version, "6.3.9");
    assert!(
        matches!(manager.state().await, UpdateState::Failed { latest: Some(ref version), .. } if version == "6.3.9")
    );
}

/// 版を示さない承認は、そのとき見つかっている正式版にだけ効く。強制適用の優先も失わない
#[tokio::test]
async fn an_unnamed_approval_covers_the_version_offered_at_that_time() {
    let (manager, _dir) = test_manager_with_gate(InferenceGate::default());
    let kind = PayloadKind::Portable {
        binary_path: "new".into(),
    };
    *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready { kind });
    manager.request_apply_force(None).await.unwrap();
    manager
        .request_apply_normal(Some("4.5.1".into()))
        .await
        .unwrap();
    let request = manager.take_apply_request().unwrap();
    assert_eq!(request.mode, ApplyRequestMode::Force);
    assert_eq!(request.version.as_deref(), Some("4.5.1"));

    manager.request_apply_normal(None).await.unwrap();
    let request = manager.take_apply_request().unwrap();
    assert_eq!(request.version.as_deref(), Some("4.5.1"));
}

/// 受け付ける間に別の版が見つかったら、その版の承認とはみなさない
#[tokio::test]
async fn an_unnamed_approval_does_not_move_to_a_version_found_meanwhile() {
    for force in [false, true] {
        let (manager, _dir) = test_manager_with_gate(InferenceGate::default());
        let kind = PayloadKind::Portable {
            binary_path: "new".into(),
        };
        let mut found = available_state_with_payload(PayloadState::Ready { kind });
        let mut state = manager.inner.state.write().await;
        *state = found.clone();

        // ロックは待った順に渡るため、最初の読取りの直後に新しい版が見つかる
        let requesting = manager.clone();
        let request = tokio::spawn(async move {
            if force {
                requesting.request_apply_force(None).await.map(|_| ())
            } else {
                requesting.request_apply_normal(None).await.map(|_| ())
            }
        });
        tokio::task::yield_now().await;
        let UpdateState::Available { latest, .. } = &mut found else {
            unreachable!()
        };
        *latest = "4.5.2".into();
        let checking = manager.clone();
        let check = tokio::spawn(async move { *checking.inner.state.write().await = found });
        tokio::task::yield_now().await;
        drop(state);

        let error = request.await.unwrap().unwrap_err();
        assert!(error.to_string().contains("v4.5.2"), "{error}");
        check.await.unwrap();
        assert_eq!(manager.take_apply_request(), None);
    }
}

/// 受け付ける前の確認が失敗しても、別の承認で始まった適用には触れない
#[tokio::test]
async fn a_refused_request_does_not_touch_the_update_in_progress() {
    let (manager, _dir) = test_manager_with_gate(InferenceGate::default());
    let applying = UpdateState::Applying {
        latest: "4.5.1".into(),
        method: ApplyMethod::WindowsSetup,
        phase: ApplyPhase::Starting,
        phase_message: ApplyPhase::Starting.message().into(),
        started_at: Utc::now(),
        timeout_at: None,
    };
    *manager.inner.state.write().await = applying;
    manager.inner.gate.start_rejecting();
    let refused = manager.approval(ApplyRequestMode::Normal, Some("4.5.1".into()));
    manager
        .record_request_failure(&refused, &anyhow::anyhow!("elevation is required"))
        .await;

    let state = manager.state().await;
    assert!(state.is_in_progress(), "{state:?}");
    assert!(manager.inner.gate.is_rejecting());
    assert!(manager.get_history().is_empty());
}

/// 承認していない版は、試してもいないため失敗と示さない
#[tokio::test]
async fn an_outdated_approval_is_not_a_failure_of_the_new_version() {
    let (manager, _dir) = test_manager_with_gate(InferenceGate::default());
    *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    let mut request = manager.approval(ApplyRequestMode::Normal, Some("4.5.0".into()));
    let error = manager.apply_flow(&mut request).await.unwrap_err();
    manager.record_request_failure(&request, &error).await;

    let state = manager.state().await;
    assert!(
        matches!(
            &state,
            UpdateState::Available { latest, payload: PayloadState::NotReady, .. }
                if latest == "4.5.1"
        ),
        "{state:?}"
    );
    let entries = manager.get_history();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].version, "4.5.0");
    let message = entries[0].message.as_deref().unwrap();
    assert!(message.contains("v4.5.1"), "{message}");
}
