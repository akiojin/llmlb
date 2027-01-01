//! ローカルエンドポイントへの OpenAI 互換 POST 転送パイプライン。
//!
//! キュー選択・ペイロード書き換え・ストリーミング/非ストリーミング転送・
//! TPS 計測・リクエスト履歴記録・レイテンシ更新を担う中核処理。

use super::{
    add_queue_headers, image_input_unsupported_message, parse_cloud_model,
    payload_requires_image_input, proxy_openai_cloud_post, update_inference_latency,
    UNSPECIFIED_IP,
};
use crate::api::error::OpenAIError;
use crate::api::model_name::resolve_runtime_model_name_for_endpoint_and_api;
use crate::api::models::load_registered_model;
use crate::api::openai_util::{
    classify_upstream_request_error, model_unavailable_response, openai_error_response,
    openai_error_response_with_type, probe_ollama_model_loaded, read_capped_body,
    sanitize_openai_payload_for_history, upstream_error_message_from_bytes,
    UPSTREAM_ERROR_SUMMARY_MAX_BYTES,
};
use crate::api::proxy::{
    forward_streaming_response_with_tps_tracking, is_failover_retryable_status,
    record_endpoint_request_stats, save_request_record,
    select_endpoint_candidates_with_queue_for_model,
    select_endpoint_candidates_with_queue_for_model_and_api, STREAM_IDLE_TIMEOUT,
};
use crate::balancer::RequestOutcome;
use crate::common::error::LbError;
use crate::common::protocol::{RecordStatus, RequestResponseRecord, RequestType, TpsApiKind};
use crate::token::extract_usage_from_response;
use crate::types::endpoint::{Endpoint, SupportedAPI};
use crate::AppState;
use axum::{
    body::Body,
    http::{HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::time::Instant;
use tracing::{error, warn};
use uuid::Uuid;

#[allow(clippy::too_many_arguments)]
pub(super) async fn proxy_openai_post(
    state: &AppState,
    payload: Value,
    target_path: &str,
    model: String,
    stream: bool,
    request_type: RequestType,
    client_ip: Option<IpAddr>,
    api_key_id: Option<Uuid>,
) -> Result<Response, OpenAIError> {
    // Cloud-prefixed model -> forward to provider API
    if parse_cloud_model(&model).is_some() {
        return proxy_openai_cloud_post(
            state,
            target_path,
            &model,
            stream,
            payload,
            request_type,
            client_ip,
            api_key_id,
        )
        .await;
    }

    // モデル名統一化: エイリアス名が渡された場合、正規名に変換して検索
    let resolved_model = {
        let found = state.balancer.endpoint_registry.find_by_model(&model).await;
        if found.is_empty() {
            // エイリアス名で見つからない場合、マッピングテーブルで正規名を解決
            if let Some(canonical) = crate::models::mapping::resolve_canonical_any(&model) {
                let canonical_found = state
                    .balancer
                    .endpoint_registry
                    .find_by_model(canonical)
                    .await;
                if !canonical_found.is_empty() {
                    canonical.to_string()
                } else {
                    model.clone()
                }
            } else {
                model.clone()
            }
        } else {
            model.clone()
        }
    };

    // モデルを知っている提供先が1つも無いときだけ「存在しない」と答える。
    // 停止中の提供先も数えるため、同期だけで登録したモデルは提供先が全て停止しても
    // 404 にならず、下の候補選択が停止中である旨の 503 を返す（#1059 AC-2）。
    if state
        .balancer
        .endpoint_registry
        .find_by_model_any_status(&resolved_model)
        .await
        .is_empty()
    {
        let is_registered = load_registered_model(&state.db_pool, &resolved_model).await?;
        if is_registered.is_none() {
            let message = format!("The model '{}' does not exist", model);
            return Ok(openai_error_response(message, StatusCode::NOT_FOUND));
        }
    }

    let request_body = sanitize_openai_payload_for_history(&payload);
    let tps_api_kind = TpsApiKind::from_request_type(request_type);
    let required_supported_api = if payload_requires_image_input(&payload) {
        Some(SupportedAPI::ImageInput)
    } else {
        None
    };
    let queued_wait_ms: Option<u128> = None;

    // FR-004: エンドポイント選択失敗時もリクエスト履歴に記録する
    // Issue #976: フェイルオーバー用に、TPS優先の順序付き候補列を取得する。
    // 候補列はこの時点のスナップショットであり、試行中のステータス変化
    // （失敗フィードバックによる Error 化など）には影響されない。
    let candidates = match if let Some(required_api) = required_supported_api {
        select_endpoint_candidates_with_queue_for_model_and_api(
            state,
            &resolved_model,
            required_api,
            tps_api_kind,
        )
        .await
    } else {
        select_endpoint_candidates_with_queue_for_model(state, &resolved_model, tps_api_kind).await
    } {
        Ok(candidates) => candidates,
        Err(e) => {
            // 候補ゼロは理由ごとに応答を分ける。能力の不足は再試行しても解消しないため
            // 400、提供先の停止は一時的なため 503 とする（SPEC #575 FR-004、#1059）。
            let no_candidates = match (&e, required_supported_api) {
                (LbError::NoCapableEndpoints(_), Some(required_api)) => Some(
                    explain_missing_image_input(state, &model, &resolved_model, required_api).await,
                ),
                (LbError::NoCapableEndpoints(_), None) => Some(no_available_nodes(&model)),
                _ => None,
            };
            let error_message = match &no_candidates {
                Some((_, message)) => message.clone(),
                None => format!("Node selection failed: {}", e),
            };
            error!(
                endpoint = %target_path,
                model = %model,
                error = %e,
                "Failed to select available node"
            );
            save_request_record(
                state.balancer.request_history.clone(),
                RequestResponseRecord::error(
                    model.clone(),
                    request_type,
                    request_body,
                    error_message.clone(),
                    // 選択自体が失敗した時点ではキュー待機は発生していない
                    0,
                    client_ip,
                    api_key_id,
                ),
            );
            return match no_candidates {
                Some((StatusCode::BAD_REQUEST, message)) => {
                    Ok(openai_error_response(message, StatusCode::BAD_REQUEST))
                }
                Some((_, message)) => Ok(model_unavailable_response(message, "no_capable_nodes")),
                None => Err(e.into()),
            };
        }
    };
    // Issue #976: 候補列を先頭から順に試行し、再試行可能な失敗では
    // 次のエンドポイントへフェイルオーバーする。全候補が失敗した場合は
    // 最後の試行の失敗をそのまま返す。
    let total_candidates = candidates.len();
    let mut last_outcome: Option<AttemptOutcome> = None;
    for (index, endpoint) in candidates.into_iter().enumerate() {
        let outcome = match attempt_openai_post_to_endpoint(
            state,
            &endpoint,
            payload.clone(),
            target_path,
            model.clone(),
            &resolved_model,
            required_supported_api,
            stream,
            request_type,
            request_body.clone(),
            tps_api_kind,
            client_ip,
            api_key_id,
            queued_wait_ms,
        )
        .await
        {
            Ok(outcome) => outcome,
            // リース完了などの内部エラーは従来どおり即時に伝播する
            Err(e) => return Err(e),
        };
        if outcome.retryable && index + 1 < total_candidates {
            warn!(
                endpoint_id = %endpoint.id,
                endpoint_name = %endpoint.name,
                attempt = index + 1,
                total_candidates,
                "Inference attempt failed; failing over to the next endpoint"
            );
            last_outcome = Some(outcome);
            continue;
        }
        return outcome.result;
    }

    // 候補が空でないことは選択時点で保証されるため通常は到達しないが、
    // 全試行が再試行可能な失敗で終わった場合は最後の失敗を返す。
    last_outcome
        .expect("at least one endpoint attempt must have run")
        .result
}

fn no_available_nodes(model: &str) -> (StatusCode, String) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        format!("No available nodes support model: {}", model),
    )
}

/// 画像入力の候補がゼロになった理由を判定する（#1059 AC-2）
async fn explain_missing_image_input(
    state: &AppState,
    model: &str,
    resolved_model: &str,
    required_api: SupportedAPI,
) -> (StatusCode, String) {
    let registry = &state.balancer.endpoint_registry;
    if !registry
        .find_by_model_and_supported_api_any_status(resolved_model, required_api)
        .await
        .is_empty()
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            format!(
                "Model '{model}' supports image input, but every endpoint that can handle it is \
                 currently unavailable. Try again after the endpoint is back online."
            ),
        );
    }
    if registry.find_by_model(resolved_model).await.is_empty() {
        return no_available_nodes(model);
    }
    (
        StatusCode::BAD_REQUEST,
        image_input_unsupported_message(model),
    )
}

/// 1エンドポイントへの推論リクエスト試行の結果（Issue #976）
struct AttemptOutcome {
    /// クライアントへ返す結果（成功、または最終試行の失敗）
    result: Result<Response, OpenAIError>,
    /// 別エンドポイントへの再試行が可能な失敗かどうか
    retryable: bool,
}

/// 単一エンドポイントへの OpenAI 互換 POST の1試行。
///
/// 統計・履歴は試行ごとに記録する。失敗時は `AttemptOutcome::retryable` で
/// フェイルオーバー可否を呼び出し側へ伝える。再試行可能な失敗は、送信エラー
/// （接続エラー・タイムアウト）、上流の 429 / 5xx、成功ステータスでの
/// 応答パース失敗、および選択直後の状態遷移によるリース取得失敗。
/// ストリーミングは応答開始（2xx 受信）後の再試行はできないため、失敗判定は
/// ヘッダー受信時点までに限る。
#[allow(clippy::too_many_arguments)]
async fn attempt_openai_post_to_endpoint(
    state: &AppState,
    endpoint: &Endpoint,
    payload: Value,
    target_path: &str,
    model: String,
    resolved_model: &str,
    required_supported_api: Option<SupportedAPI>,
    stream: bool,
    request_type: RequestType,
    request_body: Value,
    tps_api_kind: Option<TpsApiKind>,
    client_ip: Option<IpAddr>,
    api_key_id: Option<Uuid>,
    queued_wait_ms: Option<u128>,
) -> Result<AttemptOutcome, OpenAIError> {
    let endpoint_id = endpoint.id;
    let endpoint_name = endpoint.name.clone();
    let endpoint_type = endpoint.endpoint_type;
    // RequestResponseRecordの互換性のため、デフォルトIP使用
    // (今後、RequestResponseRecordのフィールドをリネームすべき)
    let endpoint_host: std::net::IpAddr = UNSPECIFIED_IP;

    // 選択直後にエンドポイントが Error / Offline へ遷移していた場合は、
    // リクエスト全体を失敗させず次の候補へ進む（FM-4）。
    let request_lease = match state.balancer.load_manager.begin_request(endpoint_id).await {
        Ok(lease) => lease,
        Err(e) => {
            return Ok(AttemptOutcome {
                result: Err(OpenAIError::from(e)),
                retryable: true,
            });
        }
    };

    let client = state.http_client.clone();
    let runtime_url = format!("{}{}", endpoint.base_url.trim_end_matches('/'), target_path);
    let start = Instant::now();
    let endpoint_models = match state
        .balancer
        .endpoint_registry
        .list_models(endpoint_id)
        .await
    {
        Ok(models) => models,
        Err(error) => {
            warn!(
                endpoint_id = %endpoint_id,
                model = %resolved_model,
                error = %error,
                "Failed to load endpoint models for request rewrite; falling back to static mapping"
            );
            Vec::new()
        }
    };
    // 取得失敗時は endpoint_models が空 Vec のため、静的マッピングのフォールバックに流れる。
    // 提供先は必須の API で選んでいるので、モデル名も同じ条件で選ぶ（#1059）。
    let upstream_model = resolve_runtime_model_name_for_endpoint_and_api(
        &model,
        resolved_model,
        &endpoint_type,
        &endpoint_models,
        required_supported_api,
    );

    // ペイロードに model が無い場合（embeddings の既定モデル）も、解決結果を上流へ送る。
    let mut upstream_payload = payload;
    if let Some(payload_object) = upstream_payload.as_object_mut() {
        payload_object.insert("model".to_string(), Value::String(upstream_model.clone()));

        // SPEC-8c32349f: ストリーミングリクエストに stream_options.include_usage を注入
        // Ollama 等のエンドポイントが最終チャンクに usage を含めるようにする
        if stream {
            if let Some(opts) = payload_object
                .entry("stream_options".to_string())
                .or_insert_with(|| json!({}))
                .as_object_mut()
            {
                opts.entry("include_usage".to_string())
                    .or_insert(json!(true));
            }
        }
    }

    let mut request_builder = client.post(&runtime_url).json(&upstream_payload);
    // タイムアウト方針（Issue #978、オーナー決定 2026-11-26）: 総量タイムアウトは
    // 非ストリーミングにのみ付与する。reqwest の per-request timeout は応答
    // ボディの読み取りにも効くため、ストリーミングに付与すると正当に時間を
    // かける生成が総量で切れてしまう。ストリーミングの無応答検出は、中継側の
    // アイドルタイムアウト（STREAM_IDLE_TIMEOUT）が担う。
    if !stream {
        request_builder = request_builder.timeout(std::time::Duration::from_secs(
            endpoint.inference_timeout_secs as u64,
        ));
    }
    if let Some(api_key) = &endpoint.api_key {
        request_builder = request_builder.bearer_auth(api_key);
    }

    let response = match request_builder.send().await {
        Ok(res) => res,
        Err(e) => {
            let duration = start.elapsed();
            let ollama_loading_model = if e.is_timeout()
                && endpoint_type == crate::types::endpoint::EndpointType::Ollama
            {
                match probe_ollama_model_loaded(
                    &client,
                    &endpoint.base_url,
                    endpoint.api_key.as_deref(),
                    &upstream_model,
                )
                .await
                {
                    Some(false) => Some(upstream_model.clone()),
                    _ => None,
                }
            } else {
                None
            };
            let classified_error = classify_upstream_request_error(
                &e,
                &runtime_url,
                endpoint.inference_timeout_secs,
                ollama_loading_model.as_deref(),
            );
            request_lease
                .complete(RequestOutcome::Error, duration)
                .await
                .map_err(OpenAIError::from)?;
            record_endpoint_request_stats(
                state.balancer.endpoint_registry.clone(),
                endpoint_id,
                model.clone(),
                false,
                0,
                0,
                tps_api_kind,
                endpoint_type,
                state.balancer.load_manager.clone(),
                state.event_bus.clone(),
            );

            // Note: This failure is fed back into the endpoint status via
            // record_endpoint_request_stats (Issue #975): repeated failures
            // move the endpoint to error/offline so selection avoids it.

            {
                let mut record = RequestResponseRecord::new(
                    endpoint_id,
                    endpoint_name.clone(),
                    endpoint_host,
                    model.clone(),
                    request_type,
                    request_body.clone(),
                    classified_error.status_code,
                    duration,
                    client_ip,
                    api_key_id,
                );
                record.status = RecordStatus::Error {
                    message: classified_error.record_message,
                };
                save_request_record(state.balancer.request_history.clone(), record);
            }

            let mut response = openai_error_response_with_type(
                classified_error.client_message,
                classified_error.error_type,
                classified_error.status_code,
            );
            if let Some(wait_ms) = queued_wait_ms {
                add_queue_headers(&mut response, wait_ms);
            }
            // 送信エラー（接続エラー・タイムアウト等）は別エンドポイントで
            // 成功する可能性があるため、再試行可能として扱う
            return Ok(AttemptOutcome {
                result: Ok(response),
                retryable: true,
            });
        }
    };

    // ストリームの場合はレスポンスをそのままパススルー
    if stream {
        let duration = start.elapsed();
        let upstream_status = response.status();
        let succeeded = upstream_status.is_success();

        let mut axum_response = if succeeded {
            {
                let record = RequestResponseRecord::new(
                    endpoint_id,
                    endpoint_name.clone(),
                    endpoint_host,
                    model.clone(),
                    request_type,
                    request_body.clone(),
                    response.status(),
                    duration,
                    client_ip,
                    api_key_id,
                );
                save_request_record(state.balancer.request_history.clone(), record);
            }
            // lease と推論レイテンシ更新は forwarder に移譲し、ストリーム完走時に
            // 実時間で確定する（ヘッダー受信時点での早期解放を避ける: lease-ttfb）。
            forward_streaming_response_with_tps_tracking(
                response,
                endpoint_id,
                model.clone(),
                tps_api_kind,
                endpoint_type,
                start,
                state.balancer.endpoint_registry.clone(),
                state.balancer.load_manager.clone(),
                state.event_bus.clone(),
                Some(request_lease),
                STREAM_IDLE_TIMEOUT,
            )
            .map_err(OpenAIError::from)?
        } else {
            // 失敗時はトークンストリームが無いため、ここで lease を完了し統計を記録する
            request_lease
                .complete(RequestOutcome::Error, duration)
                .await
                .map_err(OpenAIError::from)?;
            record_endpoint_request_stats(
                state.balancer.endpoint_registry.clone(),
                endpoint_id,
                model.clone(),
                false,
                0,
                0,
                tps_api_kind,
                endpoint_type,
                state.balancer.load_manager.clone(),
                state.event_bus.clone(),
            );

            let status = response.status();
            let headers = response.headers().clone();
            let body_bytes = response.bytes().await.unwrap_or_default();
            let message = upstream_error_message_from_bytes(status, &body_bytes);

            let mut record = RequestResponseRecord::new(
                endpoint_id,
                endpoint_name.clone(),
                endpoint_host,
                model.clone(),
                request_type,
                request_body.clone(),
                status,
                duration,
                client_ip,
                api_key_id,
            );
            record.status = RecordStatus::Error {
                message: message.clone(),
            };
            save_request_record(state.balancer.request_history.clone(), record);

            let mut response = Response::new(Body::from(body_bytes));
            *response.status_mut() = status;
            {
                let response_headers = response.headers_mut();
                for (name, value) in headers.iter() {
                    if let (Ok(header_name), Ok(header_value)) = (
                        HeaderName::from_bytes(name.as_str().as_bytes()),
                        HeaderValue::from_bytes(value.as_bytes()),
                    ) {
                        response_headers.insert(header_name, header_value);
                    }
                }
            }
            if !response
                .headers()
                .contains_key(axum::http::header::CONTENT_TYPE)
            {
                response.headers_mut().insert(
                    axum::http::header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                );
            }
            response
        };
        if let Some(wait_ms) = queued_wait_ms {
            add_queue_headers(&mut axum_response, wait_ms);
        }
        // ストリーミングの再試行判定はヘッダー受信時点まで: 2xx を受けた後は
        // 再試行しない。非2xx はステータスが再試行対象の場合のみ再試行する
        return Ok(AttemptOutcome {
            result: Ok(axum_response),
            retryable: !succeeded && is_failover_retryable_status(upstream_status),
        });
    }

    if !response.status().is_success() {
        let duration = start.elapsed();
        request_lease
            .complete(RequestOutcome::Error, duration)
            .await
            .map_err(OpenAIError::from)?;
        record_endpoint_request_stats(
            state.balancer.endpoint_registry.clone(),
            endpoint_id,
            model.clone(),
            false,
            0,
            0,
            tps_api_kind,
            endpoint_type,
            state.balancer.load_manager.clone(),
            state.event_bus.clone(),
        );

        // Note: This failure is fed back into the endpoint status via
        // record_endpoint_request_stats (Issue #975): repeated failures
        // move the endpoint to error/offline so selection avoids it.

        let status = response.status();
        // OpenAI互換経路では upstream 非2xx は 502 に正規化して返す
        let status_code = StatusCode::BAD_GATEWAY;
        // ボディはエラー要約にしか使わず、クライアントには新規 JSON を返すため、
        // 巨大ボディによるメモリ枯渇を避けて先頭部分のみ読み取る。
        let body_bytes = read_capped_body(response, UPSTREAM_ERROR_SUMMARY_MAX_BYTES).await;
        let message = upstream_error_message_from_bytes(status, &body_bytes);

        {
            let mut record = RequestResponseRecord::new(
                endpoint_id,
                endpoint_name.clone(),
                endpoint_host,
                model.clone(),
                request_type,
                request_body.clone(),
                StatusCode::BAD_GATEWAY,
                duration,
                client_ip,
                api_key_id,
            );
            record.status = RecordStatus::Error {
                message: message.clone(),
            };
            save_request_record(state.balancer.request_history.clone(), record);
        }

        let payload = json!({
            "error": {
                "message": message,
                "type": "endpoint_upstream_error",
                "code": status_code.as_u16(),
            }
        });

        let mut response = (status_code, Json(payload)).into_response();
        if let Some(wait_ms) = queued_wait_ms {
            add_queue_headers(&mut response, wait_ms);
        }
        return Ok(AttemptOutcome {
            result: Ok(response),
            retryable: is_failover_retryable_status(status),
        });
    }

    let parsed = response.json::<Value>().await;
    let duration = start.elapsed();

    match parsed {
        Ok(mut body) => {
            if let Some(body_object) = body.as_object_mut() {
                body_object.insert("model".to_string(), Value::String(model.clone()));
            }

            // レスポンスからトークン使用量を抽出
            let token_usage = extract_usage_from_response(&body);

            request_lease
                .complete_with_tokens(RequestOutcome::Success, duration, token_usage.clone())
                .await
                .map_err(OpenAIError::from)?;
            // SPEC-f8e3a1b7: 成功時に推論レイテンシを更新
            update_inference_latency(&state.balancer.endpoint_registry, endpoint_id, duration);
            // SPEC-4bb5b55f: TPS計測用にoutput_tokensとdurationを渡す
            let tps_output_tokens = token_usage
                .as_ref()
                .and_then(|u| u.output_tokens)
                .unwrap_or(0) as u64;
            let tps_duration_ms = if tps_output_tokens > 0 {
                duration.as_millis().max(1) as u64
            } else {
                0
            };
            record_endpoint_request_stats(
                state.balancer.endpoint_registry.clone(),
                endpoint_id,
                model.clone(),
                true,
                tps_output_tokens,
                tps_duration_ms,
                tps_api_kind,
                endpoint_type,
                state.balancer.load_manager.clone(),
                state.event_bus.clone(),
            );

            // RequestResponseRecordにトークン情報を保存
            let (input_tokens, output_tokens, total_tokens) = token_usage
                .as_ref()
                .map(|u| (u.input_tokens, u.output_tokens, u.total_tokens))
                .unwrap_or((None, None, None));

            {
                let mut record = RequestResponseRecord::new(
                    endpoint_id,
                    endpoint_name,
                    endpoint_host,
                    model,
                    request_type,
                    request_body,
                    StatusCode::OK,
                    duration,
                    client_ip,
                    api_key_id,
                );
                record.response_body = Some(body.clone());
                record.input_tokens = input_tokens;
                record.output_tokens = output_tokens;
                record.total_tokens = total_tokens;
                save_request_record(state.balancer.request_history.clone(), record);
            }

            let mut response = (StatusCode::OK, Json(body)).into_response();
            if let Some(wait_ms) = queued_wait_ms {
                add_queue_headers(&mut response, wait_ms);
            }
            Ok(AttemptOutcome {
                result: Ok(response),
                retryable: false,
            })
        }
        Err(e) => {
            request_lease
                .complete(RequestOutcome::Error, duration)
                .await
                .map_err(OpenAIError::from)?;
            record_endpoint_request_stats(
                state.balancer.endpoint_registry.clone(),
                endpoint_id,
                model.clone(),
                false,
                0,
                0,
                tps_api_kind,
                endpoint_type,
                state.balancer.load_manager.clone(),
                state.event_bus.clone(),
            );

            // Note: This failure is fed back into the endpoint status via
            // record_endpoint_request_stats (Issue #975): repeated failures
            // move the endpoint to error/offline so selection avoids it.

            {
                let mut record = RequestResponseRecord::new(
                    endpoint_id,
                    endpoint_name,
                    endpoint_host,
                    model,
                    request_type,
                    request_body,
                    StatusCode::BAD_GATEWAY,
                    duration,
                    client_ip,
                    api_key_id,
                );
                record.status = RecordStatus::Error {
                    message: format!("Failed to parse OpenAI response: {}", e),
                };
                save_request_record(state.balancer.request_history.clone(), record);
            }

            // 成功ステータスで応答をパースできないのは上流の異常であり、
            // 別エンドポイントでは正常な応答が得られる可能性がある
            Ok(AttemptOutcome {
                result: Err(
                    LbError::Http(format!("Failed to parse OpenAI response: {}", e)).into(),
                ),
                retryable: true,
            })
        }
    }
}
