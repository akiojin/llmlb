use super::*;
use crate::types::endpoint::{
    Endpoint, EndpointCapability, EndpointModel, EndpointStatus, EndpointType, SupportedAPI,
};
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::Request;
use axum::routing::post;
use axum::Router;
use tower::ServiceExt;
use uuid::Uuid;
use wiremock::matchers::header;

// Issue #1008: /v1/images/* プロキシの改善（PR #1004 CodeRabbit Major 指摘）。
// 1. 上流送信時に endpoint.api_key の Bearer 認証ヘッダーを付与する
// 2. エンドポイント選択を要求 model で絞る（モデル既知で画像生成の提供先が
//    無い場合は誤配送せず 503）
// 3. 要求を書き換えない（未知フィールドを保持し、省略フィールドへ既定値を
//    追加しない。multipart の未知フィールドも保持する）

fn image_router(state: AppState) -> Router {
    Router::new()
        .route(
            "/v1/images/generations",
            post(crate::api::images::generations),
        )
        .route("/v1/images/edits", post(crate::api::images::edits))
        .route(
            "/v1/images/variations",
            post(crate::api::images::variations),
        )
        .with_state(state)
}

async fn post_json(app: Router, uri: &str, body: serde_json::Value) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request");
    request
        .extensions_mut()
        .insert(ConnectInfo("127.0.0.1:0".parse::<SocketAddr>().unwrap()));
    let response = app.oneshot(request).await.expect("router response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("response body");
    (status, bytes.to_vec())
}

async fn post_multipart(app: Router, uri: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder()
        .method("POST")
        .uri(uri)
        .header(
            "content-type",
            "multipart/form-data; boundary=----llmlb-test-boundary",
        )
        .body(Body::from(body))
        .expect("request");
    request
        .extensions_mut()
        .insert(ConnectInfo("127.0.0.1:0".parse::<SocketAddr>().unwrap()));
    let response = app.oneshot(request).await.expect("router response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1_000_000)
        .await
        .expect("response body");
    (status, bytes.to_vec())
}

async fn add_image_endpoint(
    state: &AppState,
    name: &str,
    base_url: String,
    api_key: Option<&str>,
    capabilities: Vec<EndpointCapability>,
) -> Uuid {
    add_image_endpoint_with_status(
        state,
        name,
        base_url,
        api_key,
        capabilities,
        EndpointStatus::Online,
    )
    .await
}

async fn add_image_endpoint_with_status(
    state: &AppState,
    name: &str,
    base_url: String,
    api_key: Option<&str>,
    capabilities: Vec<EndpointCapability>,
    status: EndpointStatus,
) -> Uuid {
    let mut endpoint = Endpoint::new(name.to_string(), base_url, EndpointType::OpenaiCompatible);
    endpoint.status = status;
    endpoint.capabilities = capabilities;
    endpoint.api_key = api_key.map(str::to_string);
    let endpoint_id = endpoint.id;
    state
        .balancer
        .endpoint_registry
        .add(endpoint)
        .await
        .expect("add endpoint");
    endpoint_id
}

async fn add_endpoint_model(
    state: &AppState,
    endpoint_id: Uuid,
    model_id: &str,
    supported_apis: Vec<SupportedAPI>,
) {
    state
        .balancer
        .endpoint_registry
        .add_model(&EndpointModel {
            endpoint_id,
            model_id: model_id.to_string(),
            capabilities: None,
            max_tokens: None,
            last_checked: None,
            supported_apis,
            canonical_name: None,
        })
        .await
        .expect("add endpoint model");
}

fn image_success_mock(path_str: &str) -> Mock {
    Mock::given(method("POST"))
        .and(path(path_str))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "created": 1700000000u64,
            "data": [{"url": "http://images.example.com/out.png"}]
        })))
}

// 1. generations: 上流へ endpoint.api_key を Bearer で付与する
#[tokio::test]
#[serial]
async fn image_generations_forwards_endpoint_api_key_as_bearer() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let image_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/generations"))
        .and(header("authorization", "Bearer upstream-secret-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "created": 1700000000u64,
            "data": [{"url": "http://images.example.com/chair.png"}]
        })))
        .mount(&image_server)
        .await;

    let endpoint_id = add_image_endpoint(
        &state,
        "sdxl-backend",
        image_server.uri(),
        Some("upstream-secret-key"),
        vec![EndpointCapability::ImageGeneration],
    )
    .await;
    add_endpoint_model(
        &state,
        endpoint_id,
        "img-model-1",
        vec![SupportedAPI::ImageGeneration],
    )
    .await;

    let (status, _bytes) = post_json(
        image_router(state),
        "/v1/images/generations",
        json!({ "model": "img-model-1", "prompt": "a chair" }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let requests = image_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(requests.len(), 1);
    std::env::remove_var("LLMLB_DATA_DIR");
}

// 3. generations: 未知フィールドを保持し、省略フィールドへ既定値を追加しない
#[tokio::test]
#[serial]
async fn image_generations_preserves_unknown_fields_without_injecting_defaults() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let image_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&image_server)
        .await;

    add_image_endpoint(
        &state,
        "raw-backend",
        image_server.uri(),
        None,
        vec![EndpointCapability::ImageGeneration],
    )
    .await;

    let (status, _bytes) = post_json(
        image_router(state),
        "/v1/images/generations",
        json!({
            "model": "raw-model",
            "prompt": "draw a cat",
            "custom_param": "keep-me",
            "seed": 7
        }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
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
    for injected in ["size", "quality", "style", "response_format"] {
        assert!(
            forwarded.get(injected).is_none(),
            "omitted field '{injected}' must not gain a default value: {forwarded}"
        );
    }
    std::env::remove_var("LLMLB_DATA_DIR");
}

// 2. generations: 要求 model を提供するエンドポイントへ振り分ける
#[tokio::test]
#[serial]
async fn image_generations_routes_to_endpoint_serving_the_model() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let serving_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&serving_server)
        .await;
    let decoy_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&decoy_server)
        .await;

    // 画像生成 capability だけを持つおとり（model は提供していない）
    add_image_endpoint(
        &state,
        "decoy-backend",
        decoy_server.uri(),
        None,
        vec![EndpointCapability::ImageGeneration],
    )
    .await;
    // model を提供する側は endpoint capability を持たない（model 対応で選ばれるべき）
    let serving_id = add_image_endpoint(
        &state,
        "serving-backend",
        serving_server.uri(),
        None,
        vec![],
    )
    .await;
    add_endpoint_model(
        &state,
        serving_id,
        "img-model-a",
        vec![SupportedAPI::ImageGeneration],
    )
    .await;

    let (status, _bytes) = post_json(
        image_router(state),
        "/v1/images/generations",
        json!({ "model": "img-model-a", "prompt": "a chair" }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let serving_requests = serving_server
        .received_requests()
        .await
        .expect("serving requests");
    assert_eq!(
        serving_requests.len(),
        1,
        "request must go to the endpoint serving the model"
    );
    let decoy_requests = decoy_server
        .received_requests()
        .await
        .expect("decoy requests");
    assert_eq!(
        decoy_requests.len(),
        0,
        "request must not go to an endpoint that does not serve the model"
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

// 2. generations: モデル既知だが画像生成の提供先が無い場合は誤配送せず 503
//    （チャット専用エンドポイントだけが提供するモデルを、別モデルしか提供
//    しない画像生成エンドポイントへ送ってはならない）
#[tokio::test]
#[serial]
async fn image_generations_known_model_without_image_provider_returns_503() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let chat_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&chat_server)
        .await;
    let image_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&image_server)
        .await;

    // 対象 model はチャット専用エンドポイント（画像生成 capability なし）だけが提供
    let chat_endpoint_id = add_image_endpoint(
        &state,
        "chat-backend",
        chat_server.uri(),
        None,
        vec![EndpointCapability::ChatCompletion],
    )
    .await;
    add_endpoint_model(
        &state,
        chat_endpoint_id,
        "chat-only-model",
        vec![SupportedAPI::ChatCompletions],
    )
    .await;
    // 画像生成エンドポイントは存在するが、対象 model は提供していない
    add_image_endpoint(
        &state,
        "image-backend",
        image_server.uri(),
        None,
        vec![EndpointCapability::ImageGeneration],
    )
    .await;

    let (status, _bytes) = post_json(
        image_router(state),
        "/v1/images/generations",
        json!({ "model": "chat-only-model", "prompt": "a chair" }),
    )
    .await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let image_requests = image_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(
        image_requests.len(),
        0,
        "request must not be misdelivered to an image endpoint not serving the model"
    );
    let chat_requests = chat_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(chat_requests.len(), 0);
    std::env::remove_var("LLMLB_DATA_DIR");
}

// 2. generations: 画像生成 capability を持ち対象 model を提供するエンドポイントは、
//    モデル同期が supported_apis へ画像生成を記録していない状態でも提供先になる
//    （モデル名推定で同期される SDXL 等の実態。契約テスト I001 と同じ構成）
#[tokio::test]
#[serial]
async fn image_generations_routes_to_capable_endpoint_serving_the_model() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let image_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&image_server)
        .await;

    let endpoint_id = add_image_endpoint(
        &state,
        "sdxl-backend",
        image_server.uri(),
        None,
        vec![EndpointCapability::ImageGeneration],
    )
    .await;
    // 同期時のモデル名推定では supported_apis に ChatCompletions だけが残る
    add_endpoint_model(
        &state,
        endpoint_id,
        "stable-diffusion-xl",
        vec![SupportedAPI::ChatCompletions],
    )
    .await;

    let (status, _bytes) = post_json(
        image_router(state),
        "/v1/images/generations",
        json!({ "model": "stable-diffusion-xl", "prompt": "a chair" }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let requests = image_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(requests.len(), 1);
    std::env::remove_var("LLMLB_DATA_DIR");
}

// 2'. generations: 登録済みモデルの提供先が全て Offline の場合は、別モデルしか
//     提供しないオンラインの画像生成エンドポイントへ誤配送せず 503 を返す
//     （find_by_model は Online のみ返すため、状態に依らない登録有無で判定する。
//     PR #1010 CodeRabbit 再レビュー Major 指摘）
#[tokio::test]
#[serial]
async fn image_generations_registered_model_with_only_offline_providers_returns_503() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let offline_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&offline_server)
        .await;
    let decoy_server = MockServer::start().await;
    image_success_mock("/v1/images/generations")
        .mount(&decoy_server)
        .await;

    // 対象 model の提供先は Offline のエンドポイントだけ
    let offline_id = add_image_endpoint_with_status(
        &state,
        "offline-sdxl-backend",
        offline_server.uri(),
        None,
        vec![EndpointCapability::ImageGeneration],
        EndpointStatus::Offline,
    )
    .await;
    add_endpoint_model(
        &state,
        offline_id,
        "offline-img-model",
        vec![SupportedAPI::ImageGeneration],
    )
    .await;
    // オンラインの画像生成エンドポイントは存在するが、対象 model は提供していない
    add_image_endpoint(
        &state,
        "online-decoy-backend",
        decoy_server.uri(),
        None,
        vec![EndpointCapability::ImageGeneration],
    )
    .await;

    let (status, _bytes) = post_json(
        image_router(state),
        "/v1/images/generations",
        json!({ "model": "offline-img-model", "prompt": "a chair" }),
    )
    .await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let decoy_requests = decoy_server
        .received_requests()
        .await
        .expect("decoy requests");
    assert_eq!(
        decoy_requests.len(),
        0,
        "request must not be misdelivered to an online endpoint not serving the model"
    );
    let offline_requests = offline_server
        .received_requests()
        .await
        .expect("offline requests");
    assert_eq!(offline_requests.len(), 0);
    std::env::remove_var("LLMLB_DATA_DIR");
}

const BOUNDARY: &str = "----llmlb-test-boundary";

fn multipart_text_field(name: &str, value: &str) -> Vec<u8> {
    format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
        .into_bytes()
}

fn multipart_file_field(name: &str, filename: &str, content_type: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
    )
    .into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
    out
}

fn multipart_end() -> Vec<u8> {
    format!("--{BOUNDARY}--\r\n").into_bytes()
}

fn dummy_png() -> Vec<u8> {
    vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
}

// 1+3. edits: Bearer を付与し、未知の multipart フィールド（テキスト/ファイル）を保持する
#[tokio::test]
#[serial]
async fn image_edits_forwards_api_key_and_unknown_fields() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let image_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/edits"))
        .and(header("authorization", "Bearer edit-secret-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "created": 1700000000u64,
            "data": [{"url": "http://images.example.com/edited.png"}]
        })))
        .mount(&image_server)
        .await;

    add_image_endpoint(
        &state,
        "edit-backend",
        image_server.uri(),
        Some("edit-secret-key"),
        vec![EndpointCapability::ImageGeneration],
    )
    .await;

    let mut body = Vec::new();
    body.extend(multipart_file_field(
        "image",
        "image.png",
        "image/png",
        &dummy_png(),
    ));
    body.extend(multipart_text_field("prompt", "make it brighter"));
    body.extend(multipart_text_field("model", "edit-model"));
    body.extend(multipart_text_field("strength", "0.7"));
    body.extend(multipart_file_field(
        "reference",
        "ref.png",
        "image/png",
        &dummy_png(),
    ));
    body.extend(multipart_end());

    let (status, _bytes) = post_multipart(image_router(state), "/v1/images/edits", body).await;

    assert_eq!(status, StatusCode::OK);
    let requests = image_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(requests.len(), 1);
    let forwarded = String::from_utf8_lossy(&requests[0].body);
    assert!(
        forwarded.contains("name=\"strength\"") && forwarded.contains("0.7"),
        "unknown text field must be preserved: {forwarded}"
    );
    assert!(
        forwarded.contains("name=\"reference\"") && forwarded.contains("filename=\"ref.png\""),
        "unknown file field must be preserved: {forwarded}"
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}

// 1+3. variations: Bearer を付与し、未知の multipart フィールドを保持する
#[tokio::test]
#[serial]
async fn image_variations_forwards_api_key_and_unknown_fields() {
    let _guard = TEST_LOCK.lock().await;
    let (state, _dir) = create_state_with_tempdir().await;

    let image_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/variations"))
        .and(header("authorization", "Bearer variation-secret-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "created": 1700000000u64,
            "data": [{"url": "http://images.example.com/variation.png"}]
        })))
        .mount(&image_server)
        .await;

    add_image_endpoint(
        &state,
        "variation-backend",
        image_server.uri(),
        Some("variation-secret-key"),
        vec![EndpointCapability::ImageGeneration],
    )
    .await;

    let mut body = Vec::new();
    body.extend(multipart_file_field(
        "image",
        "image.png",
        "image/png",
        &dummy_png(),
    ));
    body.extend(multipart_text_field("model", "variation-model"));
    body.extend(multipart_text_field("guidance", "7.5"));
    body.extend(multipart_end());

    let (status, _bytes) = post_multipart(image_router(state), "/v1/images/variations", body).await;

    assert_eq!(status, StatusCode::OK);
    let requests = image_server
        .received_requests()
        .await
        .expect("recorded requests");
    assert_eq!(requests.len(), 1);
    let forwarded = String::from_utf8_lossy(&requests[0].body);
    assert!(
        forwarded.contains("name=\"guidance\"") && forwarded.contains("7.5"),
        "unknown text field must be preserved: {forwarded}"
    );
    std::env::remove_var("LLMLB_DATA_DIR");
}
