use super::*;
use crate::common::protocol::ImageGenerationRequest;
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

    let payload: ImageGenerationRequest = serde_json::from_value(json!({
        "model": "sdxl-base-1.0",
        "prompt": "a chair"
    }))
    .expect("image generation payload");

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
