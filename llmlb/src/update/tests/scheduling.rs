use super::*;

// スケジュールループのテストは `start_paused` で仮想時間を使う。仮想時間はすべてのタスクが
// 待機状態になるまで進まないため、ループの判定はホストの負荷に関係なく待機の満了前に完了する (#754)。

/// スケジュールループが適用を要求するまで待つ。上限は仮想時間で数える。
async fn wait_for_schedule_request(manager: &UpdateManager) -> ApplyRequest {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(request) = manager.take_apply_request() {
                return request;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the schedule loop should request the update")
}

/// 5 秒間隔のスケジュールループに、起動直後・5 秒後・10 秒後の 3 回判定させる。
async fn let_schedule_loop_tick_three_times() {
    tokio::time::sleep(Duration::from_secs(11)).await;
}

// =======================================================================
// T232: アイドル時適用トリガー — in_flight=0でスケジュール起動
// =======================================================================
#[tokio::test(start_paused = true)]
async fn idle_schedule_triggers_when_in_flight_zero() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate.clone());

    // Set up available state.
    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    // Create idle schedule.
    let sched = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Idle,
        scheduled_at: None,
        scheduled_by: "admin".to_string(),
        target_version: "4.5.1".to_string(),
        created_at: Utc::now(),
    };
    manager
        .create_schedule(sched)
        .expect("schedule should be created");

    // No in-flight requests → in_flight == 0.
    assert_eq!(gate.in_flight(), 0);

    // Start schedule loop.
    manager.start_schedule_loop();

    // Apply request should have been triggered for the scheduled version only.
    let request = wait_for_schedule_request(&manager).await;
    assert_eq!(request.mode, ApplyRequestMode::Normal);
    assert_eq!(request.version.as_deref(), Some("4.5.1"));
    assert_eq!(request.schedule, manager.get_schedule().unwrap());
    // 適用が始まるまでは、取消しとチャンネルの切替から見えるように残す
    assert!(request.schedule.is_some());
}

#[tokio::test(start_paused = true)]
async fn idle_schedule_does_not_trigger_while_busy() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate.clone());

    // Set up available state.
    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    // Simulate in-flight request.
    let _guard = gate.begin_for_test();

    let sched = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Idle,
        scheduled_at: None,
        scheduled_by: "admin".to_string(),
        target_version: "4.5.1".to_string(),
        created_at: Utc::now(),
    };
    manager
        .create_schedule(sched)
        .expect("schedule should be created");

    manager.start_schedule_loop();
    let_schedule_loop_tick_three_times().await;

    // Schedule should still exist (not triggered).
    assert!(
        manager.get_schedule().unwrap().is_some(),
        "schedule should remain while requests are in-flight"
    );

    // No apply request should be pending.
    let mode = pending_mode(&manager);
    assert_eq!(mode, None, "should not trigger while busy");
}

#[test]
fn scheduled_mode_requires_scheduled_at() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    let sched = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Scheduled,
        scheduled_at: None,
        scheduled_by: "admin".to_string(),
        target_version: "4.5.1".to_string(),
        created_at: Utc::now(),
    };

    let err = manager
        .create_schedule(sched)
        .expect_err("scheduled mode without scheduled_at must be rejected");
    assert!(
        err.to_string()
            .contains("scheduled_at is required when mode is scheduled"),
        "unexpected error: {err}"
    );
}

// =======================================================================
// T233: 時刻指定適用トリガー — 指定時刻到達でドレイン開始
// =======================================================================
#[tokio::test(start_paused = true)]
async fn scheduled_time_triggers_when_past_due() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    // Schedule for 1 second ago (already past due).
    let scheduled_at = Utc::now() - chrono::Duration::seconds(1);
    let sched = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Scheduled,
        scheduled_at: Some(scheduled_at),
        scheduled_by: "admin".to_string(),
        target_version: "4.5.1".to_string(),
        created_at: Utc::now(),
    };
    manager
        .create_schedule(sched)
        .expect("schedule should be created");

    manager.start_schedule_loop();

    let request = wait_for_schedule_request(&manager).await;
    assert_eq!(
        request.mode,
        ApplyRequestMode::Normal,
        "scheduled trigger should request normal apply"
    );
}

#[tokio::test(start_paused = true)]
async fn scheduled_time_does_not_trigger_when_target_version_mismatch() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    {
        let mut state = available_state_with_payload(PayloadState::NotReady);
        if let UpdateState::Available { latest, .. } = &mut state {
            *latest = "4.5.2".to_string();
        }
        *manager.inner.state.write().await = state;
    }

    let sched = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Scheduled,
        scheduled_at: Some(Utc::now() - chrono::Duration::seconds(1)),
        scheduled_by: "admin".to_string(),
        target_version: "4.5.1".to_string(),
        created_at: Utc::now(),
    };
    manager
        .create_schedule(sched)
        .expect("schedule should be created");

    manager.start_schedule_loop();
    let_schedule_loop_tick_three_times().await;

    assert!(
        manager.get_schedule().unwrap().is_some(),
        "schedule should remain when target version no longer matches latest"
    );
    assert_eq!(
        pending_mode(&manager),
        None,
        "target version mismatch must not trigger apply"
    );
}

#[tokio::test(start_paused = true)]
async fn malformed_scheduled_without_time_does_not_trigger() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    // Simulate malformed persisted data from an older version.
    let malformed = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Scheduled,
        scheduled_at: None,
        scheduled_by: "admin".to_string(),
        target_version: "4.5.1".to_string(),
        created_at: Utc::now(),
    };
    manager.inner.schedule_store.save(&malformed).unwrap();

    manager.start_schedule_loop();
    let_schedule_loop_tick_three_times().await;

    assert!(
        manager.get_schedule().unwrap().is_some(),
        "malformed scheduled entry should not be consumed automatically"
    );
    assert_eq!(
        pending_mode(&manager),
        None,
        "malformed scheduled entry must never trigger apply"
    );
}

#[tokio::test(start_paused = true)]
async fn scheduled_time_does_not_trigger_before_time() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    {
        *manager.inner.state.write().await = available_state_with_payload(PayloadState::NotReady);
    }

    // Schedule for 60 seconds from now (far future, won't trigger in test).
    let scheduled_at = Utc::now() + chrono::Duration::seconds(60);
    let sched = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Scheduled,
        scheduled_at: Some(scheduled_at),
        scheduled_by: "admin".to_string(),
        target_version: "4.5.1".to_string(),
        created_at: Utc::now(),
    };
    manager
        .create_schedule(sched)
        .expect("schedule should be created");

    manager.start_schedule_loop();

    let_schedule_loop_tick_three_times().await;

    assert!(
        manager.get_schedule().unwrap().is_some(),
        "schedule should not trigger before scheduled_at"
    );
    assert_eq!(
        pending_mode(&manager),
        None,
        "should not trigger before time"
    );
}

// =======================================================================
// UpdateManager: cancel_schedule errors when no schedule exists
// =======================================================================
#[tokio::test]
async fn cancel_schedule_errors_when_empty() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    let err = manager
        .cancel_schedule()
        .await
        .expect_err("should error when no schedule");
    assert!(err.to_string().contains("No schedule exists"));
}

// =======================================================================
// UpdateManager: create_schedule errors on duplicate
// =======================================================================
#[test]
fn create_schedule_errors_on_duplicate() {
    let gate = InferenceGate::default();
    let (manager, _tmp) = test_manager_with_gate(gate);

    let sched = schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Idle,
        scheduled_at: None,
        scheduled_by: "admin".to_string(),
        target_version: "5.0.0".to_string(),
        created_at: Utc::now(),
    };

    manager.create_schedule(sched.clone()).unwrap();

    let err = manager
        .create_schedule(sched)
        .expect_err("should error on duplicate schedule");
    assert!(err.to_string().contains("already exists"));
}

fn idle_schedule(target: &str) -> schedule::UpdateSchedule {
    schedule::UpdateSchedule {
        mode: schedule::ScheduleMode::Idle,
        scheduled_at: None,
        scheduled_by: "admin".to_string(),
        target_version: target.to_string(),
        created_at: Utc::now(),
    }
}

/// 4.5.1 を適用できる状態にし、予約した適用が要求されるところまで進める
async fn triggered_schedule() -> (UpdateManager, ApplyRequest, tempfile::TempDir) {
    let (manager, tmp) = test_manager_with_gate(InferenceGate::default());
    let kind = PayloadKind::Portable {
        binary_path: "new".to_string(),
    };
    *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready { kind });
    manager.create_schedule(idle_schedule("4.5.1")).unwrap();
    manager.start_schedule_loop();
    let request = wait_for_schedule_request(&manager).await;
    (manager, request, tmp)
}

#[tokio::test(start_paused = true)]
async fn a_schedule_is_used_up_when_the_update_starts() {
    let (manager, mut request, _tmp) = triggered_schedule().await;
    let _guard = manager.inner.gate.begin_for_test();
    let events = crate::events::create_shared_event_bus();
    let mut changes = events.subscribe();
    manager.set_event_bus(events);
    let applying = manager.clone();
    let apply = tokio::spawn(async move { applying.apply_flow(&mut request).await });
    tokio::time::timeout(Duration::from_secs(30), async {
        while !manager.state().await.is_in_progress() {
            changes.recv().await.unwrap();
        }
    })
    .await
    .expect("the update should start");
    assert_eq!(manager.get_schedule().unwrap(), None);
    apply.abort();
}

/// 消せない予約のまま始めると、再起動のたびに同じ適用を繰り返す
#[tokio::test(start_paused = true)]
async fn an_update_does_not_start_while_its_schedule_cannot_be_removed() {
    let (manager, mut request, tmp) = triggered_schedule().await;
    #[cfg(windows)]
    let _open = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(tmp.path().join("update-schedule.json"))
            .unwrap()
    };
    #[cfg(unix)]
    let set_mode = |mode| {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(mode)).unwrap();
    };
    #[cfg(unix)]
    set_mode(0o555);
    // 始めてしまった場合に、実行ファイルを置き換えるところまで進ませない
    let _guard = manager.inner.gate.begin_for_test();
    let applied =
        tokio::time::timeout(Duration::from_secs(30), manager.apply_flow(&mut request)).await;
    #[cfg(unix)]
    set_mode(0o755);

    let error = applied.expect("the update should be refused").unwrap_err();
    assert!(error.to_string().contains("schedule"), "{error:#}");
    let state = manager.state().await;
    assert!(matches!(state, UpdateState::Available { .. }), "{state:?}");
    assert!(!manager.inner.gate.is_rejecting());
}

/// 読めない予約が残っているかもしれない間は、直接の承認でも始めない
#[tokio::test(start_paused = true)]
async fn an_update_does_not_start_while_the_schedule_cannot_be_read() {
    let (manager, tmp) = test_manager_with_gate(InferenceGate::default());
    let kind = PayloadKind::Portable {
        binary_path: "new".into(),
    };
    *manager.inner.state.write().await = available_state_with_payload(PayloadState::Ready { kind });
    fs::write(tmp.path().join("update-schedule.json"), "broken").unwrap();
    // 始めてしまった場合に、実行ファイルを置き換えるところまで進ませない
    let _guard = manager.inner.gate.begin_for_test();
    let mut request = manager.approval(ApplyRequestMode::Normal, Some("4.5.1".into()));
    let error = tokio::time::timeout(Duration::from_secs(30), manager.apply_flow(&mut request))
        .await
        .expect("the update should be refused")
        .unwrap_err();
    assert!(error.to_string().contains("schedule"), "{error:#}");
    assert!(!manager.state().await.is_in_progress());
}

/// 要求を取り出す前でも後でも、取り消した予約は適用しない。その後に作った予約にも触れない
#[tokio::test(start_paused = true)]
async fn a_cancelled_schedule_is_not_applied() {
    let (manager, mut request, _tmp) = triggered_schedule().await;
    let_schedule_loop_tick_three_times().await;
    manager.cancel_schedule().await.unwrap();
    assert_eq!(manager.take_apply_request(), None);

    let mut later = idle_schedule("4.5.1");
    later.mode = schedule::ScheduleMode::Scheduled;
    later.scheduled_at = Some(Utc::now() + chrono::Duration::days(1));
    manager.create_schedule(later.clone()).unwrap();
    let error = manager.apply_flow(&mut request).await.unwrap_err();
    manager.record_request_failure(&request, &error).await;

    let state = manager.state().await;
    assert!(matches!(state, UpdateState::Available { .. }), "{state:?}");
    assert!(!manager.inner.gate.is_rejecting());

    // 取得の間に候補がなくなっても同じ
    *manager.inner.state.write().await = UpdateState::UpToDate { checked_at: None };
    manager.record_request_failure(&request, &error).await;
    let state = manager.state().await;
    assert!(matches!(state, UpdateState::UpToDate { .. }), "{state:?}");

    // その後の確認が失敗していても、確認の失敗を別の理由で置き換えない
    manager
        .record_check_failure(manager.selection(), "check failed".into())
        .await;
    manager.record_request_failure(&request, &error).await;
    let state = manager.state().await;
    assert!(
        matches!(&state, UpdateState::Failed { message, .. } if message == "check failed"),
        "{state:?}"
    );
    assert!(manager.get_history().is_empty());
    assert_eq!(manager.get_schedule().unwrap(), Some(later));
}

/// 旧版へ戻している間に作られた正式版の予約は、RC版の予約を取り消しても残る
#[tokio::test]
async fn cancelling_a_candidate_keeps_the_schedule_made_by_an_older_program() {
    let (manager, tmp) = test_manager_with_gate(InferenceGate::default());
    let candidate = idle_schedule("99.0.0-rc.1");
    let stable = idle_schedule("98.0.0");
    manager.create_schedule(candidate.clone()).unwrap();
    fs::write(
        tmp.path().join("update-schedule.json"),
        serde_json::to_vec(&stable).unwrap(),
    )
    .unwrap();
    assert_eq!(manager.get_schedule().unwrap(), Some(candidate));
    manager.cancel_schedule().await.unwrap();
    assert_eq!(manager.get_schedule().unwrap(), Some(stable));
}

/// 失敗した予約を残すと、次の確認のたびに適用をやり直してしまう
#[tokio::test(start_paused = true)]
async fn a_failed_schedule_is_not_retried() {
    let (manager, request, _tmp) = triggered_schedule().await;
    let error = anyhow::anyhow!("download failed");
    manager.record_request_failure(&request, &error).await;
    let state = manager.state().await;
    assert!(matches!(state, UpdateState::Failed { .. }), "{state:?}");
    assert_eq!(manager.get_schedule().unwrap(), None);
    assert_eq!(manager.get_history().len(), 1);
}

/// 取得の間の確認で候補がなくなったら、その確認の結果を残し、承認した版の失敗だけを記録する
#[tokio::test(start_paused = true)]
async fn a_failure_after_the_candidate_is_gone_is_recorded_for_the_approved_version() {
    let (manager, scheduled, _tmp) = triggered_schedule().await;
    let direct = manager.approval(ApplyRequestMode::Normal, Some("4.5.1".into()));
    *manager.inner.state.write().await = UpdateState::UpToDate { checked_at: None };
    let error = anyhow::anyhow!("The available update is no longer v4.5.1");

    for (count, request) in [(1, scheduled), (2, direct)] {
        manager.record_request_failure(&request, &error).await;
        let state = manager.state().await;
        assert!(matches!(state, UpdateState::UpToDate { .. }), "{state:?}");
        let entries = manager.get_history();
        assert_eq!(entries.len(), count);
        assert!(entries.iter().all(|entry| entry.version == "4.5.1"));
        assert_eq!(manager.get_schedule().unwrap(), None);
    }
}

/// 始めた後の失敗は、記録する前に別の版が見つかっても、試した版の失敗として残す
#[tokio::test(start_paused = true)]
async fn a_started_schedule_that_failed_is_recorded_even_if_another_version_was_found() {
    let (manager, mut request, _tmp) = triggered_schedule().await;
    manager.cancel_schedule().await.unwrap();
    request.started = true;
    let mut found = available_state_with_payload(PayloadState::NotReady);
    if let UpdateState::Available { latest, .. } = &mut found {
        *latest = "4.5.2".into();
    }
    *manager.inner.state.write().await = found;
    let error = anyhow::anyhow!("Drain timed out");
    manager.record_request_failure(&request, &error).await;
    let state = manager.state().await;
    assert_eq!(state.offered_version(), Some("4.5.2"), "{state:?}");
    let entries = manager.get_history();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].version, "4.5.1");
}

/// 切戻した旧版は `update-schedule.json` だけを読み、対象の版を確かめずに即時の予約を適用する
#[tokio::test]
async fn a_scheduled_candidate_is_not_left_where_an_older_program_reads_it() {
    let (manager, tmp) = test_manager_with_gate(InferenceGate::default());
    let shared = tmp.path().join("update-schedule.json");
    let candidate = idle_schedule("99.0.0-rc.1");
    manager.create_schedule(candidate.clone()).unwrap();
    assert!(!shared.exists());
    assert_eq!(manager.get_schedule().unwrap(), Some(candidate));
    assert!(manager.create_schedule(idle_schedule("98.0.0")).is_err());
    manager.cancel_schedule().await.unwrap();
    assert_eq!(manager.get_schedule().unwrap(), None);

    manager.create_schedule(idle_schedule("98.0.0")).unwrap();
    assert!(shared.exists());
}

/// 取得失敗後に予約を削除できなくても、再起動・権限復旧で適用をやり直さない。
#[tokio::test(start_paused = true)]
async fn failed_schedule_cleanup_never_replays_the_approval() {
    let (manager, mut request, tmp) = triggered_schedule().await;
    let mut available = available_state_with_payload(PayloadState::NotReady);
    if let UpdateState::Available {
        portable_asset_url, ..
    } = &mut available
    {
        *portable_asset_url = None;
    }
    *manager.inner.state.write().await = available.clone();
    let error = manager.apply_flow(&mut request).await.unwrap_err();
    assert!(error.to_string().contains("asset"), "{error:#}");
    assert_eq!(manager.get_schedule().unwrap(), request.schedule);

    // ファイルを同名のディレクトリに置き換え、特権実行でも remove_file を失敗させる。
    let file = fs::read_dir(tmp.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("update-schedule")
        })
        .unwrap();
    let saved = tmp.path().join("saved");
    fs::rename(&file, &saved).unwrap();
    fs::create_dir(&file).unwrap();
    manager.record_request_failure(&request, &error).await;
    fs::remove_dir(&file).unwrap();
    fs::rename(saved, &file).unwrap();
    assert_eq!(manager.get_schedule().unwrap(), None);
    assert!(matches!(manager.state().await, UpdateState::Failed { .. }));

    let restarted = UpdateManager::new_with_data_dir(
        reqwest::Client::new(),
        InferenceGate::default(),
        ShutdownController::default(),
        tmp.path(),
    )
    .unwrap();
    *restarted.inner.state.write().await = available.clone();
    restarted.restore_schedule();
    assert_eq!(restarted.get_schedule().unwrap(), None);
    assert_eq!(restarted.take_apply_request(), None);
    *manager.inner.state.write().await = available;
    let_schedule_loop_tick_three_times().await;
    assert_eq!(manager.take_apply_request(), None);
    assert!(!file.exists());
}
