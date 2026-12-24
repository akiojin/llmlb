//! Dashboard smoke tests
//!
//! Axum ロードバランサーを直接呼び出し、ダッシュボードの主要なHTTP経路が期待通りに
//! 応答することを確認する。UI機能の最小限のE2E保証として利用する。
//!
//! NOTE: NodeRegistry廃止（SPEC-e8e9326e）に伴い、一部のテストは
//! EndpointRegistryベースのテストに移行が必要です。

mod support;

use axum::{
    body::{to_bytes, Body},
    http::{header, HeaderMap, Request, StatusCode},
};
use std::io::Read;
use support::lb::create_test_lb;
use tower::ServiceExt;

#[tokio::test]
async fn dashboard_serves_static_index() {
    let (lb, _db_pool) = create_test_lb().await;

    let response = lb
        .clone()
        .oneshot(
            Request::builder()
                .uri("/dashboard/index.html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, 1024 * 1024).await.unwrap();

    let content_type = parts
        .headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    assert!(
        content_type.starts_with("text/html"),
        "content-type was {content_type}"
    );
    assert!(
        bytes.starts_with(b"<!DOCTYPE html>"),
        "unexpected body prefix: {:?}",
        &bytes[..bytes.len().min(32)]
    );
}

#[tokio::test]
async fn dashboard_static_index_is_react_app() {
    // Dashboard is now a React SPA - verify app shell is served correctly
    let (lb, _db_pool) = create_test_lb().await;

    let response = lb
        .clone()
        .oneshot(
            Request::builder()
                .uri("/dashboard/index.html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let html = String::from_utf8(bytes.to_vec()).expect("dashboard html should be valid utf-8");

    // React app mount point
    assert!(
        html.contains("id=\"root\""),
        "dashboard should have React mount point: {html}"
    );

    // Should reference bundled JavaScript
    assert!(
        html.contains("<script") && html.contains("</script>"),
        "dashboard should reference bundled scripts: {html}"
    );

    // Should have appropriate title
    assert!(
        html.contains("Dashboard"),
        "dashboard should have Dashboard in title: {html}"
    );
}

// --- Issue #1071: 静的ファイルの圧縮と長期キャッシュ ---

async fn get_static(lb: &axum::Router, uri: &str, gzip: bool) -> (HeaderMap, Vec<u8>) {
    let mut request = Request::builder().uri(uri);
    if gzip {
        request = request.header(header::ACCEPT_ENCODING, "gzip, deflate, br");
    }
    let response = lb
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{uri}");
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, 16 * 1024 * 1024).await.unwrap();
    (parts.headers, bytes.to_vec())
}

/// index.html が読み込むハッシュ付きファイルの URL
async fn hashed_asset_urls(lb: &axum::Router) -> Vec<String> {
    let (_, html) = get_static(lb, "/dashboard/", false).await;
    let html = String::from_utf8(html).unwrap();
    let urls: Vec<String> = html
        .split('"')
        .filter(|part| part.starts_with("/dashboard/assets/"))
        .map(str::to_string)
        .collect();
    assert!(urls.iter().any(|url| url.ends_with(".js")), "{urls:?}");
    assert!(urls.iter().any(|url| url.ends_with(".css")), "{urls:?}");
    urls
}

#[tokio::test]
async fn dashboard_assets_are_compressed_for_clients_that_accept_gzip() {
    let (lb, _db_pool) = create_test_lb().await;
    let (mut plain_total, mut gzip_total) = (0, 0);

    for url in hashed_asset_urls(&lb).await {
        let (headers, plain) = get_static(&lb, &url, false).await;
        assert!(!headers.contains_key(header::CONTENT_ENCODING), "{url}");

        let (headers, compressed) = get_static(&lb, &url, true).await;
        assert_eq!(headers[header::CONTENT_ENCODING], "gzip", "{url}");
        assert!(
            headers[header::VARY]
                .to_str()
                .unwrap()
                .to_ascii_lowercase()
                .contains("accept-encoding"),
            "{url}"
        );
        let mut decoded = Vec::new();
        flate2::read::GzDecoder::new(compressed.as_slice())
            .read_to_end(&mut decoded)
            .unwrap();
        assert!(decoded == plain, "{url}: 展開した内容が元と異なる");

        plain_total += plain.len();
        gzip_total += compressed.len();
    }
    assert!(
        gzip_total * 100 < plain_total * 40,
        "転送量が {plain_total} バイトから {gzip_total} バイトにしか減っていない"
    );
}

#[tokio::test]
async fn dashboard_caches_only_hashed_assets() {
    let (lb, _db_pool) = create_test_lb().await;

    for url in hashed_asset_urls(&lb).await {
        for gzip in [false, true] {
            let (headers, _) = get_static(&lb, &url, gzip).await;
            assert_eq!(
                headers[header::CACHE_CONTROL],
                "public, max-age=31536000, immutable",
                "{url}"
            );
        }
    }

    // 名前が変わらないファイルは、更新後に古い内容を使い続けないよう毎回確認させる
    for url in [
        "/dashboard",
        "/dashboard/",
        "/dashboard/index.html",
        "/dashboard/login.html",
        "/dashboard/favicon.svg",
    ] {
        let (headers, _) = get_static(&lb, url, true).await;
        assert_eq!(headers[header::CACHE_CONTROL], "no-cache", "{url}");
    }

    let missing = lb
        .oneshot(
            Request::builder()
                .uri("/dashboard/assets/missing-00000000.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(!missing.headers().contains_key(header::CACHE_CONTROL));
}

// NOTE: 以下のテストはSPEC-e8e9326e（NodeRegistry廃止）により削除済み:
// - dashboard_nodes_and_stats_reflect_registry
// - dashboard_request_history_tracks_activity
// - dashboard_overview_returns_combined_payload
// - dashboard_node_metrics_endpoint_returns_history
//
// EndpointRegistryベースのテストは llmlb/tests/e2e/dashboard_flow_test.rs で実装済み。
