use super::*;

#[tokio::test]
#[serial]
async fn chat_image_input_routes_to_image_input_endpoint() {
    use crate::types::endpoint::{EndpointType, SupportedAPI};
    use axum::extract::{ConnectInfo, State};

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let text_only_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({
            "error": {
                "message": "text-only endpoint should not receive image input"
            }
        })))
        .mount(&text_only_server)
        .await;

    let image_input_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "chatcmpl-image-input",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "vision-ok"},
                "finish_reason": "stop"
            }]
        })))
        .mount(&image_input_server)
        .await;

    add_online_chat_endpoint_with_supported_apis(
        &state,
        "text-only-endpoint",
        text_only_server.uri(),
        "vision-model",
        60,
        EndpointType::LmStudio,
        vec![SupportedAPI::ChatCompletions],
    )
    .await;
    add_online_chat_endpoint_with_supported_apis(
        &state,
        "image-input-endpoint",
        image_input_server.uri(),
        "vision-model",
        60,
        EndpointType::LmStudio,
        vec![SupportedAPI::ChatCompletions, SupportedAPI::ImageInput],
    )
    .await;

    let response = super::chat_completions(
            ConnectInfo("127.0.0.1:0".parse::<SocketAddr>().unwrap()),
            HeaderMap::new(),
            State(state),
            None,
            Json(json!({
                "model": "vision-model",
                "messages": [{
                    "role": "user",
                    "content": [
                        {"type": "text", "text": "Describe this image briefly."},
                        {"type": "image_url", "image_url": {"url": "data:image/png;base64,iVBORw0KGgo="}}
                    ]
                }],
                "stream": false
            })),
        )
        .await
        .expect("image input chat response");

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("response body");
    let body: serde_json::Value = serde_json::from_slice(&bytes).expect("json body");
    assert_eq!(
        body["choices"][0]["message"]["content"].as_str(),
        Some("vision-ok")
    );

    assert_eq!(
        text_only_server
            .received_requests()
            .await
            .expect("text-only requests")
            .len(),
        0
    );
    assert_eq!(
        image_input_server
            .received_requests()
            .await
            .expect("image input requests")
            .len(),
        1
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

async fn send_image_chat(state: &AppState, model: &str) -> (StatusCode, serde_json::Value) {
    send_chat(
        state,
        json!({
            "model": model,
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "text", "text": "Describe this image briefly."},
                    {"type": "image_url", "image_url": {"url": "data:image/png;base64,iVBORw0KGgo="}}
                ]
            }]
        }),
    )
    .await
}

async fn send_chat(
    state: &AppState,
    payload: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    use axum::extract::{ConnectInfo, State};
    use axum::response::IntoResponse;

    let response = super::chat_completions(
        ConnectInfo("127.0.0.1:0".parse::<SocketAddr>().unwrap()),
        HeaderMap::new(),
        State(state.clone()),
        None,
        Json(payload),
    )
    .await
    .unwrap_or_else(|error| error.into_response());
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("response body");
    (status, serde_json::from_slice(&bytes).expect("json body"))
}

/// #1059 AC-2: 稼働中の提供先がどれも画像入力に非対応なら、理由の分かる 400 を返す。
#[tokio::test]
#[serial]
async fn chat_image_input_without_capable_endpoint_explains_missing_capability() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;
    add_online_chat_endpoint(
        &state,
        "text-only-endpoint",
        "http://127.0.0.1:9".to_string(),
        "text-model",
        60,
    )
    .await;

    let (status, body) = send_image_chat(&state, "text-model").await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["type"], "invalid_request_error");
    let message = body["error"]["message"].as_str().expect("message");
    assert!(
        message.contains("Model 'text-model' does not support image input"),
        "{message}"
    );
    assert!(message.contains("image_input"), "{message}");
    assert!(message.contains("sync"), "{message}");
    std::env::remove_var("LLMLB_DATA_DIR");
}

/// #1059 AC-2: 画像対応の提供先が停止中なら、一時的な不足だと分かる 503 を返す。
#[tokio::test]
#[serial]
async fn chat_image_input_with_offline_capable_endpoint_reports_unavailability() {
    use crate::types::endpoint::{EndpointStatus, EndpointType, SupportedAPI};

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;
    add_online_chat_endpoint(
        &state,
        "text-only-endpoint",
        "http://127.0.0.1:9".to_string(),
        "mixed-model",
        60,
    )
    .await;
    let vision_id = add_online_chat_endpoint_with_supported_apis(
        &state,
        "vision-endpoint",
        "http://127.0.0.1:10".to_string(),
        "mixed-model",
        60,
        EndpointType::Strata,
        vec![SupportedAPI::ChatCompletions, SupportedAPI::ImageInput],
    )
    .await;
    state
        .balancer
        .endpoint_registry
        .update_status(vision_id, EndpointStatus::Offline, None, None)
        .await
        .expect("mark endpoint offline");

    let (status, body) = send_image_chat(&state, "mixed-model").await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["error"]["code"], "no_capable_nodes");
    let message = body["error"]["message"].as_str().expect("message");
    assert!(message.contains("image input"), "{message}");
    assert!(message.contains("mixed-model"), "{message}");
    std::env::remove_var("LLMLB_DATA_DIR");
}

/// #1059 AC-2: 同期だけで登録した唯一の提供先が停止しても、未知モデルの 404 にはせず、
/// 停止中である旨の 503 を返す。
#[tokio::test]
#[serial]
async fn chat_image_input_with_only_synced_endpoint_offline_reports_unavailability() {
    use crate::types::endpoint::{Endpoint, EndpointStatus, EndpointType};

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;
    let strata = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "object": "list",
            "data": [{
                "id": "qwen4-35b-a3b-ultra",
                "object": "model",
                "owned_by": "strata",
                "architecture": {
                    "input_modalities": ["text", "image"],
                    "output_modalities": ["text"]
                }
            }]
        })))
        .mount(&strata)
        .await;

    // モデルは同期でだけ登録する。models テーブルにも、別の提供先にも載せない。
    let registry = &state.balancer.endpoint_registry;
    let mut endpoint = Endpoint::new("Strata".to_string(), strata.uri(), EndpointType::Strata);
    endpoint.status = EndpointStatus::Online;
    let endpoint_id = endpoint.id;
    registry.add(endpoint).await.expect("add endpoint");
    crate::sync::sync_models_with_type(
        &state.db_pool,
        &state.http_client,
        endpoint_id,
        &strata.uri(),
        None,
        5,
        Some(EndpointType::Strata),
    )
    .await
    .expect("sync models");
    registry
        .refresh_model_mappings(endpoint_id)
        .await
        .expect("refresh model mappings");
    assert!(
        crate::api::models::load_registered_model(&state.db_pool, "qwen4-35b-a3b-ultra")
            .await
            .expect("load registered model")
            .is_none(),
        "the model must be known only through the endpoint sync"
    );

    registry
        .update_status(endpoint_id, EndpointStatus::Offline, None, None)
        .await
        .expect("mark endpoint offline");

    let (status, body) = send_image_chat(&state, "qwen4-35b-a3b-ultra").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["error"]["code"], "no_capable_nodes");
    let message = body["error"]["message"].as_str().expect("message");
    assert!(message.contains("qwen4-35b-a3b-ultra"), "{message}");
    assert!(message.contains("supports image input"), "{message}");
    assert!(message.contains("currently unavailable"), "{message}");

    // テキストのみの要求でも、停止中のモデルを「存在しない」とは答えない。
    let (status, body) = send_chat(
        &state,
        json!({
            "model": "qwen4-35b-a3b-ultra",
            "messages": [{"role": "user", "content": "hello"}]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["error"]["code"], "no_capable_nodes");

    // どの提供先も知らないモデルは、従来どおり 404 のまま。
    let (status, body) = send_image_chat(&state, "unknown-model").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("message")
            .contains("does not exist"),
        "{body}"
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

/// #1059 AC-1: 同じ提供先に、同じ正規名を指す画像対応の行と非対応の行があるとき、
/// 画像つき要求は画像対応の行のモデル名で上流へ送る。
#[tokio::test]
#[serial]
async fn chat_image_input_uses_the_image_capable_model_row_of_the_endpoint() {
    use crate::types::endpoint::SupportedAPI;
    use crate::types::endpoint::{Endpoint, EndpointModel, EndpointStatus, EndpointType};

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}}]
        })))
        .mount(&server)
        .await;

    let registry = &state.balancer.endpoint_registry;
    let mut endpoint = Endpoint::new(
        "mixed-endpoint".to_string(),
        server.uri(),
        EndpointType::OpenaiCompatible,
    );
    endpoint.status = EndpointStatus::Online;
    let endpoint_id = endpoint.id;
    registry.add(endpoint).await.expect("add endpoint");
    // 非対応の行を先に登録し、名前順でも先に並ぶようにする。
    for (model_id, supported_apis) in [
        ("acme-vision-a", vec![SupportedAPI::ChatCompletions]),
        (
            "acme-vision-b",
            vec![SupportedAPI::ChatCompletions, SupportedAPI::ImageInput],
        ),
    ] {
        registry
            .add_model(&EndpointModel {
                endpoint_id,
                model_id: model_id.to_string(),
                capabilities: None,
                max_tokens: None,
                last_checked: None,
                supported_apis,
                canonical_name: Some("Acme/Vision-Model".to_string()),
            })
            .await
            .expect("add endpoint model");
    }

    let (status, body) = send_image_chat(&state, "Acme/Vision-Model").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // テキストのみの要求は、従来どおり一覧の先頭の一致行で送る。
    let (status, body) = send_chat(
        &state,
        json!({
            "model": "Acme/Vision-Model",
            "messages": [{"role": "user", "content": "hello"}]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let sent_models: Vec<String> = server
        .received_requests()
        .await
        .expect("received requests")
        .iter()
        .map(|request| {
            let body: serde_json::Value = serde_json::from_slice(&request.body).expect("json");
            body["model"].as_str().expect("model").to_string()
        })
        .collect();
    assert_eq!(sent_models, vec!["acme-vision-b", "acme-vision-a"]);
    std::env::remove_var("LLMLB_DATA_DIR");
}

/// #1059 AC-1: 登録済みモデルの情報が古くても、エンドポイントの申告があれば配信する。
#[tokio::test]
#[serial]
async fn chat_image_input_trusts_endpoint_report_over_registered_metadata() {
    use crate::types::endpoint::{EndpointType, SupportedAPI};

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "vision-ok"}}]
        })))
        .mount(&server)
        .await;
    let model = crate::registry::models::ModelInfo::new(
        "registered-vision".to_string(),
        0,
        String::new(),
        0,
        vec![],
    );
    crate::db::models::ModelStorage::new(state.db_pool.clone())
        .save_model(&model)
        .await
        .expect("save model");

    // 申告が無い間は、登録済みモデルの情報どおり拒否する。
    let (status, _) = send_image_chat(&state, "registered-vision").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let endpoint_id = add_online_chat_endpoint_with_supported_apis(
        &state,
        "vision-endpoint",
        server.uri(),
        "registered-vision",
        60,
        EndpointType::Strata,
        vec![SupportedAPI::ChatCompletions, SupportedAPI::ImageInput],
    )
    .await;
    let (status, body) = send_image_chat(&state, "registered-vision").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // 申告したエンドポイントが停止したら、非対応の 400 ではなく一時的な 503 になる。
    state
        .balancer
        .endpoint_registry
        .update_status(
            endpoint_id,
            crate::types::endpoint::EndpointStatus::Offline,
            None,
            None,
        )
        .await
        .expect("mark endpoint offline");
    let (status, body) = send_image_chat(&state, "registered-vision").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    std::env::remove_var("LLMLB_DATA_DIR");
}

#[tokio::test]
#[serial]
async fn direct_routing_body_read_failure_releases_active_request() {
    use crate::types::endpoint::{
        Endpoint, EndpointModel, EndpointStatus, EndpointType, SupportedAPI,
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind listener");
    let addr = listener.local_addr().expect("listener addr");
    tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let mut read_buf = [0u8; 4096];
            let _ = socket.read(&mut read_buf).await;
            // Intentionally send fewer bytes than Content-Length to force body read failure.
            let response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 256\r\nConnection: close\r\n\r\n{\"id\":\"truncated\"}";
            let _ = socket.write_all(response).await;
            let _ = socket.shutdown().await;
        }
    });

    let mut endpoint = Endpoint::new(
        "broken-endpoint".to_string(),
        format!("http://{addr}"),
        EndpointType::OpenaiCompatible,
    );
    endpoint.status = EndpointStatus::Online;
    let endpoint_id = endpoint.id;
    state
        .balancer
        .endpoint_registry
        .add(endpoint)
        .await
        .expect("add endpoint");
    state
        .balancer
        .endpoint_registry
        .add_model(&EndpointModel {
            endpoint_id,
            model_id: "broken-model".to_string(),
            capabilities: None,
            max_tokens: None,
            last_checked: None,
            supported_apis: vec![SupportedAPI::ChatCompletions],
            canonical_name: None,
        })
        .await
        .expect("add endpoint model");

    let payload = json!({
        "model": "broken-model",
        "messages": [{"role":"user","content":"hello"}]
    });
    let result = proxy_openai_post(
        &state,
        payload,
        "/v1/chat/completions",
        "broken-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await;

    assert!(
        result.is_err(),
        "expected upstream body read failure to return error"
    );

    let snapshot = state
        .balancer
        .load_manager
        .snapshot(endpoint_id)
        .await
        .expect("snapshot");
    assert_eq!(
        snapshot.active_requests, 0,
        "active request count must be released on body read error"
    );
}

#[tokio::test]
#[serial]
async fn upstream_timeout_returns_gateway_timeout_response() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let server = MockServer::start().await;
    let delayed_body = json!({
        "id": "chatcmpl-timeout",
        "object": "chat.completion",
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": "slow"},
            "finish_reason": "stop"
        }]
    });
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_secs(2))
                .set_body_json(delayed_body),
        )
        .mount(&server)
        .await;

    let endpoint_id =
        add_online_chat_endpoint(&state, "timeout-endpoint", server.uri(), "timeout-model", 1)
            .await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "timeout-model",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "timeout-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("timeout should return response");

    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    let body = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("timeout body");
    let json: serde_json::Value = serde_json::from_slice(&body).expect("timeout json");
    let expected_message = format!(
        "Upstream request to {}/v1/chat/completions timed out after 1 seconds",
        server.uri()
    );
    assert_eq!(
        json["error"]["message"].as_str(),
        Some(expected_message.as_str())
    );
    assert_eq!(json["error"]["type"], "timeout");
    assert_eq!(json["error"]["code"], 504);

    let records = wait_for_history_records(&state, |records| !records.is_empty()).await;
    let snapshot = state
        .balancer
        .load_manager
        .snapshot(endpoint_id)
        .await
        .expect("snapshot");
    assert_eq!(snapshot.active_requests, 0);

    assert_eq!(records.len(), 1);
    assert!(matches!(records[0].status, RecordStatus::Error { .. }));
}

#[tokio::test]
#[serial]
async fn canonical_model_routes_to_alias_backed_endpoint_and_rewrites_payload() {
    use crate::types::endpoint::{
        Endpoint, EndpointModel, EndpointStatus, EndpointType, SupportedAPI,
    };

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_partial_json(json!({"model": "gpt-oss:20b"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "chatcmpl-alias",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "ok"},
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 1,
                "completion_tokens": 1,
                "total_tokens": 2
            }
        })))
        .mount(&server)
        .await;

    let mut endpoint = Endpoint::new(
        "ollama-alias".to_string(),
        server.uri(),
        EndpointType::Ollama,
    );
    endpoint.status = EndpointStatus::Online;
    let endpoint_id = endpoint.id;
    state
        .balancer
        .endpoint_registry
        .add(endpoint)
        .await
        .expect("add endpoint");
    state
        .balancer
        .endpoint_registry
        .add_model(&EndpointModel {
            endpoint_id,
            model_id: "gpt-oss:20b".to_string(),
            capabilities: None,
            max_tokens: None,
            last_checked: None,
            supported_apis: vec![SupportedAPI::ChatCompletions],
            canonical_name: Some("openai/gpt-oss-20b".to_string()),
        })
        .await
        .expect("add endpoint model");

    let payload = json!({
        "model": "openai/gpt-oss-20b",
        "messages": [{"role":"user","content":"hello"}]
    });
    let response = proxy_openai_post(
        &state,
        payload,
        "/v1/chat/completions",
        "openai/gpt-oss-20b".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("canonical request should succeed");

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
#[serial]
async fn ollama_cold_start_timeout_returns_model_loading_error() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/ps"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "models": []
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_secs(2))
                .set_body_json(json!({
                    "id": "chatcmpl-cold-start",
                    "object": "chat.completion",
                    "choices": [{
                        "index": 0,
                        "message": {"role": "assistant", "content": "slow"},
                        "finish_reason": "stop"
                    }]
                })),
        )
        .mount(&server)
        .await;

    add_online_chat_endpoint_with_type(
        &state,
        "ollama-loading-endpoint",
        server.uri(),
        "qwen3:30b",
        1,
        crate::types::endpoint::EndpointType::Ollama,
    )
    .await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "qwen3:30b",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "qwen3:30b".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("ollama cold-start timeout should return response");

    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    let body = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("model loading body");
    let json: serde_json::Value = serde_json::from_slice(&body).expect("model loading json");
    assert_eq!(json["error"]["type"], "model_loading");
    assert!(
        json["error"]["message"]
            .as_str()
            .expect("model loading message")
            .contains("still loading"),
        "expected model loading hint in response body"
    );

    let requests = server.received_requests().await.expect("recorded requests");
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].url.path(), "/v1/chat/completions");
    assert_eq!(requests[1].url.path(), "/api/ps");
}

#[tokio::test]
#[serial]
async fn ollama_success_does_not_probe_load_state() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "chatcmpl-success",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "ok"},
                "finish_reason": "stop"
            }]
        })))
        .mount(&server)
        .await;

    add_online_chat_endpoint_with_type(
        &state,
        "ollama-success-endpoint",
        server.uri(),
        "qwen3:30b",
        5,
        crate::types::endpoint::EndpointType::Ollama,
    )
    .await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "qwen3:30b",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "qwen3:30b".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("ollama success should return response");

    assert_eq!(response.status(), StatusCode::OK);

    let requests = server.received_requests().await.expect("recorded requests");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.path(), "/v1/chat/completions");
}

#[tokio::test]
#[serial]
async fn canonical_model_routes_to_secondary_lm_studio_alias_and_rewrites_payload() {
    use crate::types::endpoint::{
        Endpoint, EndpointModel, EndpointStatus, EndpointType, SupportedAPI,
    };

    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(body_partial_json(
            json!({"model": "qwen/qwen3.5-35b-a3b:2"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "chatcmpl-lmstudio-alias",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "ok"},
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 1,
                "completion_tokens": 1,
                "total_tokens": 2
            }
        })))
        .mount(&server)
        .await;

    let mut endpoint = Endpoint::new(
        "lmstudio-secondary-alias".to_string(),
        server.uri(),
        EndpointType::LmStudio,
    );
    endpoint.status = EndpointStatus::Online;
    let endpoint_id = endpoint.id;
    state
        .balancer
        .endpoint_registry
        .add(endpoint)
        .await
        .expect("add endpoint");
    state
        .balancer
        .endpoint_registry
        .add_model(&EndpointModel {
            endpoint_id,
            model_id: "qwen/qwen3.5-35b-a3b:2".to_string(),
            capabilities: None,
            max_tokens: None,
            last_checked: None,
            supported_apis: vec![SupportedAPI::ChatCompletions],
            canonical_name: Some("Qwen/Qwen3.5-35B-A3B".to_string()),
        })
        .await
        .expect("add endpoint model");

    let payload = json!({
        "model": "Qwen/Qwen3.5-35B-A3B",
        "messages": [{"role":"user","content":"hello"}]
    });
    let response = proxy_openai_post(
        &state,
        payload,
        "/v1/chat/completions",
        "Qwen/Qwen3.5-35B-A3B".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("canonical request should succeed");

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
#[serial]
async fn upstream_connect_failure_returns_bad_gateway_response() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind listener");
    let addr = listener.local_addr().expect("listener addr");
    drop(listener);

    add_online_chat_endpoint(
        &state,
        "connect-failure-endpoint",
        format!("http://{addr}"),
        "connect-failure-model",
        5,
    )
    .await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "connect-failure-model",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "connect-failure-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("connect failure should return response");

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("connect failure body");
    let json: serde_json::Value = serde_json::from_slice(&body).expect("connect failure json");
    let expected_message =
        format!("Failed to connect to upstream: http://{addr}/v1/chat/completions");
    assert_eq!(
        json["error"]["message"].as_str(),
        Some(expected_message.as_str())
    );
    assert_eq!(json["error"]["type"], "connection_error");
    assert_eq!(json["error"]["code"], 502);
}

/// Issue #976: 優先エンドポイントに高い TPS を種付けし、選択順を決定的にする。
async fn seed_tps_priority(state: &AppState, endpoint_id: uuid::Uuid, model_id: &str) {
    state
        .balancer
        .load_manager
        .update_tps(
            endpoint_id,
            model_id.to_string(),
            crate::common::protocol::TpsApiKind::ChatCompletions,
            1000,
            1000,
        )
        .await;
}

fn failover_success_body(content: &str) -> serde_json::Value {
    json!({
        "id": "chatcmpl-failover",
        "object": "chat.completion",
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": content},
            "finish_reason": "stop"
        }],
        "usage": {
            "prompt_tokens": 1,
            "completion_tokens": 1,
            "total_tokens": 2
        }
    })
}

#[tokio::test]
#[serial]
async fn failover_on_upstream_500_succeeds_via_second_endpoint() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let failing_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({
            "error": {"message": "backend exploded"}
        })))
        .mount(&failing_server)
        .await;

    let healthy_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(failover_success_body("failover-ok")),
        )
        .mount(&healthy_server)
        .await;

    let failing_id = add_online_chat_endpoint(
        &state,
        "failing-endpoint",
        failing_server.uri(),
        "failover-model",
        60,
    )
    .await;
    add_online_chat_endpoint(
        &state,
        "healthy-endpoint",
        healthy_server.uri(),
        "failover-model",
        60,
    )
    .await;
    seed_tps_priority(&state, failing_id, "failover-model").await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "failover-model",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "failover-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("failover should return response");

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("failover body");
    let body: serde_json::Value = serde_json::from_slice(&bytes).expect("failover json");
    assert_eq!(
        body["choices"][0]["message"]["content"].as_str(),
        Some("failover-ok")
    );
    assert_eq!(
        failing_server
            .received_requests()
            .await
            .expect("failing requests")
            .len(),
        1
    );
    assert_eq!(
        healthy_server
            .received_requests()
            .await
            .expect("healthy requests")
            .len(),
        1
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

#[tokio::test]
#[serial]
async fn failover_on_connect_error_succeeds_via_second_endpoint() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    // 接続できない宛先（bind して即 drop したポート）
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind listener");
    let dead_addr = listener.local_addr().expect("listener addr");
    drop(listener);

    let healthy_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(failover_success_body("connect-ok")))
        .mount(&healthy_server)
        .await;

    let dead_id = add_online_chat_endpoint(
        &state,
        "dead-endpoint",
        format!("http://{dead_addr}"),
        "failover-connect-model",
        5,
    )
    .await;
    add_online_chat_endpoint(
        &state,
        "healthy-endpoint",
        healthy_server.uri(),
        "failover-connect-model",
        60,
    )
    .await;
    seed_tps_priority(&state, dead_id, "failover-connect-model").await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "failover-connect-model",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "failover-connect-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("connect failover should return response");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        healthy_server
            .received_requests()
            .await
            .expect("healthy requests")
            .len(),
        1
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

#[tokio::test]
#[serial]
async fn failover_does_not_retry_client_error_400() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let bad_request_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": {"message": "invalid request"}
        })))
        .mount(&bad_request_server)
        .await;

    let healthy_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(failover_success_body("unused")))
        .mount(&healthy_server)
        .await;

    let bad_id = add_online_chat_endpoint(
        &state,
        "bad-request-endpoint",
        bad_request_server.uri(),
        "failover-400-model",
        60,
    )
    .await;
    add_online_chat_endpoint(
        &state,
        "healthy-endpoint",
        healthy_server.uri(),
        "failover-400-model",
        60,
    )
    .await;
    seed_tps_priority(&state, bad_id, "failover-400-model").await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "failover-400-model",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "failover-400-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("400 should return response without failover");

    // 従来どおり上流 4xx は 502 に正規化して返し、別エンドポイントへは再試行しない
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(
        bad_request_server
            .received_requests()
            .await
            .expect("bad request requests")
            .len(),
        1
    );
    assert_eq!(
        healthy_server
            .received_requests()
            .await
            .expect("healthy requests")
            .len(),
        0
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

#[tokio::test]
#[serial]
async fn failover_all_candidates_fail_returns_last_failure() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let failing_server_a = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({
            "error": {"message": "a exploded"}
        })))
        .mount(&failing_server_a)
        .await;

    let failing_server_b = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(503).set_body_json(json!({
            "error": {"message": "b unavailable"}
        })))
        .mount(&failing_server_b)
        .await;

    let a_id = add_online_chat_endpoint(
        &state,
        "failing-a",
        failing_server_a.uri(),
        "failover-all-fail-model",
        60,
    )
    .await;
    add_online_chat_endpoint(
        &state,
        "failing-b",
        failing_server_b.uri(),
        "failover-all-fail-model",
        60,
    )
    .await;
    seed_tps_priority(&state, a_id, "failover-all-fail-model").await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "failover-all-fail-model",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "failover-all-fail-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("all-fail should return response");

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(
        failing_server_a
            .received_requests()
            .await
            .expect("a requests")
            .len(),
        1
    );
    assert_eq!(
        failing_server_b
            .received_requests()
            .await
            .expect("b requests")
            .len(),
        1
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

#[tokio::test]
#[serial]
async fn failover_attempts_are_capped() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    // 候補が上限（3回）より多くても、試行は上限までで止まる
    let mut servers = Vec::new();
    for i in 0..4 {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(500).set_body_json(json!({
                "error": {"message": "exploded"}
            })))
            .mount(&server)
            .await;
        add_online_chat_endpoint(
            &state,
            &format!("capped-endpoint-{i}"),
            server.uri(),
            "failover-capped-model",
            60,
        )
        .await;
        servers.push(server);
    }

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "failover-capped-model",
            "messages": [{"role":"user","content":"hello"}]
        }),
        "/v1/chat/completions",
        "failover-capped-model".to_string(),
        false,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("capped failover should return response");

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let mut total_requests = 0;
    for server in &servers {
        total_requests += server
            .received_requests()
            .await
            .expect("capped requests")
            .len();
    }
    assert_eq!(total_requests, 3);
    std::env::remove_var("LLMLB_DATA_DIR");
}

#[tokio::test]
#[serial]
async fn failover_on_streaming_upstream_500_succeeds_via_second_endpoint() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let failing_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({
            "error": {"message": "stream backend exploded"}
        })))
        .mount(&failing_server)
        .await;

    let healthy_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(
                    "data: {\"id\":\"chatcmpl-stream\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"stream-ok\"},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n",
                ),
        )
        .mount(&healthy_server)
        .await;

    let failing_id = add_online_chat_endpoint(
        &state,
        "stream-failing-endpoint",
        failing_server.uri(),
        "failover-stream-model",
        60,
    )
    .await;
    add_online_chat_endpoint(
        &state,
        "stream-healthy-endpoint",
        healthy_server.uri(),
        "failover-stream-model",
        60,
    )
    .await;
    seed_tps_priority(&state, failing_id, "failover-stream-model").await;

    let response = proxy_openai_post(
        &state,
        json!({
            "model": "failover-stream-model",
            "messages": [{"role":"user","content":"hello"}],
            "stream": true
        }),
        "/v1/chat/completions",
        "failover-stream-model".to_string(),
        true,
        RequestType::Chat,
        None,
        None,
    )
    .await
    .expect("streaming failover should return response");

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("streaming failover body");
    let body_text = String::from_utf8_lossy(&bytes);
    assert!(
        body_text.contains("stream-ok"),
        "expected streamed content from healthy endpoint, got: {body_text}"
    );
    assert_eq!(
        failing_server
            .received_requests()
            .await
            .expect("failing requests")
            .len(),
        1
    );
    assert_eq!(
        healthy_server
            .received_requests()
            .await
            .expect("healthy requests")
            .len(),
        1
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}
