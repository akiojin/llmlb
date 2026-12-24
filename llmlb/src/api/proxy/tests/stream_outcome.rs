//! Issue #981: 異常終了ストリームの成否計上と SSE 行バッファ上限のテスト
//!
//! 中断されたストリームを成功として計上しないことと、行バッファの上限で
//! 破棄しても後続の行を処理できることの検証。proxy.rs の行数上限
//! （FR-009）のため tests 配下へ分離した。

use super::*;

// --- Issue #981: 異常終了ストリームは成功として計上しない ---

async fn setup_stats_test_registry() -> (
    crate::registry::endpoints::EndpointRegistry,
    crate::balancer::LoadManager,
    crate::events::SharedEventBus,
    uuid::Uuid,
) {
    let pool = sqlx::SqlitePool::connect("sqlite::memory:")
        .await
        .expect("create test db");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("run migrations");
    let registry = crate::registry::endpoints::EndpointRegistry::new(pool)
        .await
        .expect("create registry");
    let endpoint = Endpoint::new(
        "drop-stats-ep".to_string(),
        "http://localhost:1".to_string(),
        crate::types::endpoint::EndpointType::OpenaiCompatible,
    );
    let endpoint_id = endpoint.id;
    registry.add(endpoint).await.expect("add endpoint");
    let load_manager = crate::balancer::LoadManager::new(Arc::new(registry.clone()));
    let event_bus = crate::events::create_shared_event_bus();
    (registry, load_manager, event_bus, endpoint_id)
}

async fn wait_for_recorded_stats(
    registry: &crate::registry::endpoints::EndpointRegistry,
    endpoint_id: uuid::Uuid,
) -> Endpoint {
    for _ in 0..200 {
        let endpoint = registry.get(endpoint_id).await.expect("endpoint exists");
        if endpoint.total_requests >= 1 {
            return endpoint;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    registry.get(endpoint_id).await.expect("endpoint exists")
}

#[tokio::test]
async fn streaming_tracker_drop_records_failure_not_success() {
    let (registry, load_manager, event_bus, endpoint_id) = setup_stats_test_registry().await;

    let response = reqwest::Response::from(
        axum::http::Response::builder()
            .status(200)
            .header("content-type", "text/event-stream")
            .body("data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n")
            .unwrap(),
    );

    let axum_response = forward_streaming_response_with_tps_tracking(
        response,
        endpoint_id,
        "m".to_string(),
        Some(TpsApiKind::ChatCompletions),
        crate::types::endpoint::EndpointType::OpenaiCompatible,
        Instant::now(),
        registry.clone(),
        load_manager,
        event_bus,
        None,
        STREAM_IDLE_TIMEOUT,
    )
    .expect("forward streaming");

    // クライアント切断を模し、ボディを消費せずに drop する
    drop(axum_response);

    let endpoint = wait_for_recorded_stats(&registry, endpoint_id).await;
    assert_eq!(endpoint.total_requests, 1);
    assert_eq!(
        endpoint.successful_requests, 0,
        "aborted stream must not be recorded as success"
    );
    assert_eq!(endpoint.failed_requests, 1);
}

#[tokio::test]
async fn streaming_tracker_completion_records_success() {
    let (registry, load_manager, event_bus, endpoint_id) = setup_stats_test_registry().await;

    let response = reqwest::Response::from(
        axum::http::Response::builder()
            .status(200)
            .header("content-type", "text/event-stream")
            .body("data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n")
            .unwrap(),
    );

    let axum_response = forward_streaming_response_with_tps_tracking(
        response,
        endpoint_id,
        "m".to_string(),
        Some(TpsApiKind::ChatCompletions),
        crate::types::endpoint::EndpointType::OpenaiCompatible,
        Instant::now(),
        registry.clone(),
        load_manager,
        event_bus,
        None,
        STREAM_IDLE_TIMEOUT,
    )
    .expect("forward streaming");

    let _ = axum::body::to_bytes(axum_response.into_body(), usize::MAX)
        .await
        .expect("consume body");

    let endpoint = wait_for_recorded_stats(&registry, endpoint_id).await;
    assert_eq!(endpoint.total_requests, 1);
    assert_eq!(endpoint.successful_requests, 1);
    assert_eq!(endpoint.failed_requests, 0);
}

// --- Issue #981: SSE行バッファの上限 ---

#[test]
fn process_sse_lines_discards_oversized_partial_line() {
    let mut buffer = Vec::new();
    let mut acc = StreamingTokenAccumulator::new("test-model");
    // 改行なしで上限（1MiB）を超える部分行はバッファに残り続けない
    let oversized = "x".repeat(2 * 1024 * 1024);
    process_sse_lines(&mut buffer, oversized.as_bytes(), &mut acc);
    assert!(
        buffer.len() <= 1024 * 1024,
        "oversized partial line must be discarded, buffer len = {}",
        buffer.len()
    );
}

#[test]
fn process_sse_lines_buffer_stays_bounded_across_chunks() {
    let mut buffer = Vec::new();
    let mut acc = StreamingTokenAccumulator::new("test-model");
    // 改行なしチャンクが続いてもバッファは上限以下に保たれる
    let chunk = "y".repeat(64 * 1024);
    for _ in 0..64 {
        process_sse_lines(&mut buffer, chunk.as_bytes(), &mut acc);
        assert!(
            buffer.len() <= 1024 * 1024,
            "buffer must stay bounded, len = {}",
            buffer.len()
        );
    }
}

#[test]
fn process_sse_lines_long_line_under_cap_still_accumulates() {
    let mut buffer = Vec::new();
    let mut acc = StreamingTokenAccumulator::new("test-model");
    // 上限未満の長い行はチャンクをまたいで蓄積され、改行で処理される
    let half = "z".repeat(256 * 1024);
    process_sse_lines(&mut buffer, half.as_bytes(), &mut acc);
    assert_eq!(buffer.len(), 256 * 1024);
    process_sse_lines(&mut buffer, half.as_bytes(), &mut acc);
    assert_eq!(buffer.len(), 512 * 1024);
    process_sse_lines(&mut buffer, b"\n", &mut acc);
    assert!(buffer.is_empty());
}

#[test]
fn process_sse_lines_recovers_after_oversized_discard() {
    let mut buffer = Vec::new();
    let mut acc = StreamingTokenAccumulator::new("test-model");
    let oversized = "x".repeat(2 * 1024 * 1024);
    process_sse_lines(&mut buffer, oversized.as_bytes(), &mut acc);
    // 上限超過で破棄された後でも、後続の通常の行は処理できる
    process_sse_lines(&mut buffer, b"data: line1\n", &mut acc);
    assert!(buffer.is_empty());
}

// --- Issue #1069: 複数バイト文字とストリーム終端 ---

/// チャンク列を行に分け、累積した本文を返す
fn accumulate(chunks: &[&[u8]]) -> String {
    let mut buffer = Vec::new();
    let mut acc = StreamingTokenAccumulator::new("test-model");
    for chunk in chunks {
        process_sse_lines(&mut buffer, chunk, &mut acc);
    }
    acc.accumulated_content().to_string()
}

#[test]
fn process_sse_lines_keeps_multibyte_text_at_every_split_position() {
    let text = "日本語の応答です👍é";
    let event = format!("data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}}}}]}}\n\n");
    let event = event.as_bytes();

    let broken: Vec<usize> = (1..event.len())
        .filter(|&i| accumulate(&[&event[..i], &event[i..]]) != text)
        .collect();
    assert!(broken.is_empty(), "本文が壊れた分割位置: {broken:?}");

    let bytes: Vec<&[u8]> = event.chunks(1).collect();
    assert_eq!(accumulate(&bytes), text, "1 バイトずつ届いた場合");
}

#[test]
fn process_sse_lines_invalid_utf8_does_not_affect_other_lines() {
    let content = accumulate(&[
        b"data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n",
        b"data: \xff\xfe\n",
        b"data: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n",
    ]);
    assert_eq!(content, "ab");
}

/// 上流が終端の空行や改行を送らずに閉じても、最後のイベントを集計すること
#[tokio::test]
async fn streaming_relay_counts_last_event_without_terminator() {
    for ending in ["\n\n", "\n", ""] {
        let (registry, load_manager, event_bus, endpoint_id) = setup_stats_test_registry().await;
        let body = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"content\":\"a\"}}}}]}}\n\ndata: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":3,\"completion_tokens\":42}}}}{ending}"
        );
        let response = reqwest::Response::from(
            axum::http::Response::builder()
                .header("content-type", "text/event-stream")
                .body(reqwest::Body::from(body.clone()))
                .unwrap(),
        );
        let relayed = forward_streaming_response_with_tps_tracking(
            response,
            endpoint_id,
            "test-model".to_string(),
            Some(TpsApiKind::ChatCompletions),
            crate::types::endpoint::EndpointType::OpenaiCompatible,
            Instant::now(),
            registry.clone(),
            load_manager,
            event_bus,
            None,
            std::time::Duration::from_secs(5),
        )
        .unwrap();
        let bytes = axum::body::to_bytes(relayed.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(bytes, body, "中継する内容は変えない");

        wait_for_recorded_stats(&registry, endpoint_id).await;
        let mut output_tokens = 0;
        for _ in 0..200 {
            output_tokens = sqlx::query_scalar::<_, i64>(
                "SELECT COALESCE(SUM(total_output_tokens), 0) FROM endpoint_daily_stats",
            )
            .fetch_one(registry.pool())
            .await
            .unwrap();
            if output_tokens > 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(output_tokens, 42, "終端 {ending:?}");
    }
}
