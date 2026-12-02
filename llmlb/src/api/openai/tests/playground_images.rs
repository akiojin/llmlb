use super::*;
use crate::types::endpoint::{Endpoint, EndpointCapability, EndpointStatus, EndpointType};
use axum::extract::{ConnectInfo, State};

// SPEC #1003: LB Playground から画像生成モデルを使うためのダッシュボード経路。
// JWT セッション版の入口が本体の images generations 処理へ接続し、
// 画像生成バックエンドの応答をそのまま返すことを検証する。
#[tokio::test]
#[serial]
async fn dashboard_playground_image_generations_proxies_to_image_backend() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let image_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/generations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "created": 1700000000u64,
            "data": [{"url": "http://images.example.com/chair.png"}]
        })))
        .mount(&image_server)
        .await;

    let mut endpoint = Endpoint::new(
        "sdxl-backend".to_string(),
        image_server.uri(),
        EndpointType::OpenaiCompatible,
    );
    endpoint.status = EndpointStatus::Online;
    endpoint.capabilities = vec![EndpointCapability::ImageGeneration];
    state
        .balancer
        .endpoint_registry
        .add(endpoint)
        .await
        .expect("add endpoint");

    let payload = json!({
        "model": "sdxl-base-1.0",
        "prompt": "a chair"
    });

    let response = super::dashboard_playground_image_generations(
        ConnectInfo("127.0.0.1:0".parse::<SocketAddr>().unwrap()),
        HeaderMap::new(),
        State(state),
        Json(payload),
    )
    .await
    .expect("dashboard playground image generations response");

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("response body");
    let body: serde_json::Value = serde_json::from_slice(&bytes).expect("json body");
    assert_eq!(
        body["data"][0]["url"].as_str(),
        Some("http://images.example.com/chair.png")
    );

    let requests = image_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.path(), "/v1/images/generations");
    std::env::remove_var("LLMLB_DATA_DIR");
}

// Issue #1008（PR #1010 CodeRabbit 再レビュー Major 指摘）: Playground 経路も
// 本体 /v1/images 経路と同様に、入力 JSON を型付き構造体へ変換せずそのまま
// 転送する。未知フィールドが落ちたり、省略した n / size / quality / style /
// response_format へ既定値が補われたりしてはならない。
#[tokio::test]
#[serial]
async fn dashboard_playground_image_generations_forwards_raw_json_without_defaults() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let image_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/generations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "created": 1700000000u64,
            "data": [{"url": "http://images.example.com/cat.png"}]
        })))
        .mount(&image_server)
        .await;

    let mut endpoint = Endpoint::new(
        "sdxl-backend".to_string(),
        image_server.uri(),
        EndpointType::OpenaiCompatible,
    );
    endpoint.status = EndpointStatus::Online;
    endpoint.capabilities = vec![EndpointCapability::ImageGeneration];
    state
        .balancer
        .endpoint_registry
        .add(endpoint)
        .await
        .expect("add endpoint");

    let payload = json!({
        "model": "sdxl-base-1.0",
        "prompt": "draw a cat",
        "custom_param": "keep-me",
        "seed": 7
    });

    let response = super::dashboard_playground_image_generations(
        ConnectInfo("127.0.0.1:0".parse::<SocketAddr>().unwrap()),
        HeaderMap::new(),
        State(state),
        Json(payload),
    )
    .await
    .expect("dashboard playground image generations response");

    assert_eq!(response.status(), StatusCode::OK);
    let requests = image_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(requests.len(), 1);
    let forwarded: serde_json::Value =
        serde_json::from_slice(&requests[0].body).expect("forwarded body is json");
    assert_eq!(
        forwarded["custom_param"].as_str(),
        Some("keep-me"),
        "unknown fields must be forwarded as-is: {forwarded}"
    );
    assert_eq!(forwarded["seed"].as_i64(), Some(7));
    for injected in ["n", "size", "quality", "style", "response_format"] {
        assert!(
            forwarded.get(injected).is_none(),
            "omitted field '{injected}' must not gain a default value: {forwarded}"
        );
    }
    std::env::remove_var("LLMLB_DATA_DIR");
}
