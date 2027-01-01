//! モデル名の解析ユーティリティ（量子化サフィックス対応）

use crate::common::error::{CommonError, LbError};
use crate::types::endpoint::{EndpointModel, EndpointType, SupportedAPI};
use serde_json::Value;

/// 量子化サフィックスを含むモデル名の解析結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedModelName {
    /// 元のモデル名（サフィックス含む）
    pub raw: String,
    /// 量子化サフィックスを除いたモデル名
    pub base: String,
    /// 量子化サフィックス（指定がある場合のみ）
    pub quantization: Option<String>,
}

/// `modelname:quantization` 形式を解析する
pub fn parse_quantized_model_name(model: &str) -> Result<ParsedModelName, LbError> {
    let Some(pos) = model.find(':') else {
        return Ok(ParsedModelName {
            raw: model.to_string(),
            base: model.to_string(),
            quantization: None,
        });
    };

    if model[pos + 1..].contains(':') || pos == 0 || pos == model.len() - 1 {
        return Err(LbError::Common(CommonError::Validation(format!(
            "Invalid model name (quantization format): {}",
            model
        ))));
    }

    Ok(ParsedModelName {
        raw: model.to_string(),
        base: model[..pos].to_string(),
        quantization: Some(model[pos + 1..].to_string()),
    })
}

/// Resolve the engine-specific runtime model name for a selected endpoint.
pub fn resolve_runtime_model_name(model: &str, endpoint_type: &EndpointType) -> String {
    crate::models::mapping::resolve_engine_name(model, endpoint_type)
        .map(|resolved| resolved.to_string())
        .unwrap_or_else(|| model.to_string())
}

/// Resolve the model name to send to the selected endpoint.
///
/// Same as [`resolve_runtime_model_name_for_endpoint_and_api`] for a request that needs no
/// particular API.
pub fn resolve_runtime_model_name_for_endpoint(
    requested_model: &str,
    selected_model: &str,
    endpoint_type: &EndpointType,
    endpoint_models: &[EndpointModel],
) -> String {
    resolve_runtime_model_name_for_endpoint_and_api(
        requested_model,
        selected_model,
        endpoint_type,
        endpoint_models,
        None,
    )
}

/// Resolve the model name to send to the selected endpoint for a request that needs
/// `required_api` (for example image input).
///
/// This is the only place that decides the upstream model name (SPEC #575 FR-040/FR-041):
///
/// 1. The `model_id` of an endpoint model whose `model_id` or `canonical_name` equals
///    `requested_model` or `selected_model`. An endpoint can list several such models. The
///    first one in list order that supports `required_api` wins; when none does, or no API
///    is required, the first one in list order wins.
/// 2. The static engine alias of `requested_model`, then of `selected_model`.
/// 3. `selected_model` as is.
///
/// The endpoint is chosen by the API its models support, so the name must come from a model
/// that supports it too. Otherwise a request with an image goes upstream under the name of a
/// model that cannot read images (#1059).
///
/// Pass an empty `endpoint_models` when the endpoint's model list could not be loaded.
pub fn resolve_runtime_model_name_for_endpoint_and_api(
    requested_model: &str,
    selected_model: &str,
    endpoint_type: &EndpointType,
    endpoint_models: &[EndpointModel],
    required_api: Option<SupportedAPI>,
) -> String {
    let is_wanted = |name: &str| name == requested_model || name == selected_model;
    let wanted: Vec<&EndpointModel> = endpoint_models
        .iter()
        .filter(|endpoint_model| {
            is_wanted(&endpoint_model.model_id)
                || endpoint_model
                    .canonical_name
                    .as_deref()
                    .is_some_and(is_wanted)
        })
        .collect();
    let supporting = required_api.and_then(|api| {
        wanted
            .iter()
            .find(|endpoint_model| endpoint_model.supported_apis.contains(&api))
    });

    if let Some(endpoint_model) = supporting.or(wanted.first()) {
        return endpoint_model.model_id.clone();
    }

    crate::models::mapping::resolve_engine_name(requested_model, endpoint_type)
        .map(str::to_string)
        .unwrap_or_else(|| resolve_runtime_model_name(selected_model, endpoint_type))
}

/// Rewrite the request payload's `model` field for the selected endpoint when needed.
pub fn rewrite_payload_model_for_endpoint(
    mut payload: Value,
    selected_model: &str,
    endpoint_type: &EndpointType,
    endpoint_models: &[EndpointModel],
) -> Value {
    let Some(requested_model) = payload.get("model").and_then(Value::as_str) else {
        return payload;
    };

    let runtime_model = resolve_runtime_model_name_for_endpoint(
        requested_model,
        selected_model,
        endpoint_type,
        endpoint_models,
    );
    if runtime_model == requested_model {
        return payload;
    }

    if let Some(object) = payload.as_object_mut() {
        object.insert("model".to_string(), Value::String(runtime_model));
    }

    payload
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    fn endpoint_model(model_id: &str, canonical_name: Option<&str>) -> EndpointModel {
        EndpointModel {
            endpoint_id: Uuid::nil(),
            model_id: model_id.to_string(),
            capabilities: None,
            max_tokens: None,
            last_checked: None,
            supported_apis: vec![SupportedAPI::ChatCompletions],
            canonical_name: canonical_name.map(str::to_string),
        }
    }

    #[test]
    fn no_colon_returns_base_only() {
        let r = parse_quantized_model_name("llama3").unwrap();
        assert_eq!(r.base, "llama3");
        assert_eq!(r.quantization, None);
        assert_eq!(r.raw, "llama3");
    }

    #[test]
    fn colon_splits_base_and_quantization() {
        let r = parse_quantized_model_name("model:Q4_K_M").unwrap();
        assert_eq!(r.base, "model");
        assert_eq!(r.quantization, Some("Q4_K_M".to_string()));
        assert_eq!(r.raw, "model:Q4_K_M");
    }

    #[test]
    fn empty_string_returns_empty_base() {
        let r = parse_quantized_model_name("").unwrap();
        assert_eq!(r.base, "");
        assert_eq!(r.quantization, None);
    }

    #[test]
    fn trailing_colon_is_error() {
        assert!(parse_quantized_model_name("model:").is_err());
    }

    #[test]
    fn leading_colon_is_error() {
        assert!(parse_quantized_model_name(":quant").is_err());
    }

    #[test]
    fn multiple_colons_is_error() {
        assert!(parse_quantized_model_name("model:q1:q2").is_err());
    }

    #[test]
    fn long_model_name() {
        let long = "a".repeat(500);
        let r = parse_quantized_model_name(&long).unwrap();
        assert_eq!(r.base, long);
        assert_eq!(r.quantization, None);
    }

    #[test]
    fn unicode_model_name() {
        let r = parse_quantized_model_name("モデル:量子化").unwrap();
        assert_eq!(r.base, "モデル");
        assert_eq!(r.quantization, Some("量子化".to_string()));
    }

    #[test]
    fn spaces_in_model_name() {
        let r = parse_quantized_model_name("my model:Q8_0").unwrap();
        assert_eq!(r.base, "my model");
        assert_eq!(r.quantization, Some("Q8_0".to_string()));
    }

    #[test]
    fn special_characters_in_model_name() {
        let r = parse_quantized_model_name("org/model-v2.1:Q4_K_S").unwrap();
        assert_eq!(r.base, "org/model-v2.1");
        assert_eq!(r.quantization, Some("Q4_K_S".to_string()));
    }

    #[test]
    fn mixed_case() {
        let r = parse_quantized_model_name("MyModel:q4_k_m").unwrap();
        assert_eq!(r.base, "MyModel");
        assert_eq!(r.quantization, Some("q4_k_m".to_string()));
    }

    #[test]
    fn parsed_model_name_partial_eq() {
        let a = ParsedModelName {
            raw: "m:Q4".to_string(),
            base: "m".to_string(),
            quantization: Some("Q4".to_string()),
        };
        let b = a.clone();
        assert_eq!(a, b);

        let c = ParsedModelName {
            raw: "m".to_string(),
            base: "m".to_string(),
            quantization: None,
        };
        assert_ne!(a, c);
    }

    #[test]
    fn resolve_runtime_model_name_uses_engine_alias_for_canonical_input() {
        let resolved = resolve_runtime_model_name("openai/gpt-oss-20b", &EndpointType::Ollama);
        assert_eq!(resolved, "gpt-oss:20b");
    }

    // SPEC #575 FR-041: エンドポイント向けモデル名の解決規則（一本化前の proxy_post の挙動が基準）

    const CANONICAL: &str = "openai/gpt-oss-20b";
    const OLLAMA_ALIAS: &str = "gpt-oss:20b";

    #[test]
    fn upstream_model_is_endpoint_model_id_matching_requested_model() {
        let endpoint_models = vec![
            endpoint_model("llama3:8b", None),
            endpoint_model(OLLAMA_ALIAS, Some(CANONICAL)),
        ];

        let resolved = resolve_runtime_model_name_for_endpoint(
            OLLAMA_ALIAS,
            OLLAMA_ALIAS,
            &EndpointType::Ollama,
            &endpoint_models,
        );

        assert_eq!(resolved, OLLAMA_ALIAS);
    }

    #[test]
    fn upstream_model_is_endpoint_model_id_matching_selected_model() {
        let endpoint_models = vec![endpoint_model("org/model", None)];

        let resolved = resolve_runtime_model_name_for_endpoint(
            "client-alias",
            "org/model",
            &EndpointType::Vllm,
            &endpoint_models,
        );

        assert_eq!(resolved, "org/model");
    }

    #[test]
    fn upstream_model_is_endpoint_model_id_whose_canonical_name_matches() {
        // vLLM には静的マッピングが無いため、結果はエンドポイントのモデル一覧からしか得られない
        let endpoint_models = vec![
            endpoint_model("llama3:8b", None),
            endpoint_model("gpt-oss-20b-awq", Some(CANONICAL)),
        ];

        let resolved = resolve_runtime_model_name_for_endpoint(
            CANONICAL,
            CANONICAL,
            &EndpointType::Vllm,
            &endpoint_models,
        );

        assert_eq!(resolved, "gpt-oss-20b-awq");
    }

    #[test]
    fn upstream_model_falls_back_to_static_mapping_when_endpoint_has_no_match() {
        let endpoint_models = vec![endpoint_model("llama3:8b", None)];

        let resolved = resolve_runtime_model_name_for_endpoint(
            CANONICAL,
            CANONICAL,
            &EndpointType::Ollama,
            &endpoint_models,
        );

        assert_eq!(resolved, OLLAMA_ALIAS);
    }

    #[test]
    fn upstream_model_is_selected_model_when_nothing_matches() {
        let endpoint_models = vec![endpoint_model("llama3:8b", None)];

        let same = resolve_runtime_model_name_for_endpoint(
            "unknown/model",
            "unknown/model",
            &EndpointType::Ollama,
            &endpoint_models,
        );
        assert_eq!(same, "unknown/model");

        let differing = resolve_runtime_model_name_for_endpoint(
            "unknown-alias",
            "unknown/model",
            &EndpointType::Ollama,
            &endpoint_models,
        );
        assert_eq!(differing, "unknown/model");
    }

    #[test]
    fn upstream_model_uses_static_mapping_when_endpoint_models_are_empty() {
        // list_models が失敗した場合、呼び出し側は空の一覧を渡す
        let mapped = resolve_runtime_model_name_for_endpoint(
            CANONICAL,
            CANONICAL,
            &EndpointType::Ollama,
            &[],
        );
        assert_eq!(mapped, OLLAMA_ALIAS);

        let unmapped = resolve_runtime_model_name_for_endpoint(
            "unknown/model",
            "unknown/model",
            &EndpointType::Ollama,
            &[],
        );
        assert_eq!(unmapped, "unknown/model");
    }

    #[test]
    fn upstream_model_follows_endpoint_list_order_over_exact_requested_id() {
        // EC-014: 要求名と同名の model_id より、一覧で先に現れた canonical 一致のモデルを採用する
        let endpoint_models = vec![
            endpoint_model(OLLAMA_ALIAS, Some(CANONICAL)),
            endpoint_model(CANONICAL, Some(CANONICAL)),
        ];

        let resolved = resolve_runtime_model_name_for_endpoint(
            CANONICAL,
            CANONICAL,
            &EndpointType::Ollama,
            &endpoint_models,
        );

        assert_eq!(resolved, OLLAMA_ALIAS);
    }

    #[test]
    fn upstream_model_static_mapping_tries_requested_before_selected() {
        let requested_mapped = resolve_runtime_model_name_for_endpoint(
            CANONICAL,
            "unknown/model",
            &EndpointType::Ollama,
            &[],
        );
        assert_eq!(requested_mapped, OLLAMA_ALIAS);

        let selected_mapped = resolve_runtime_model_name_for_endpoint(
            "unknown-alias",
            CANONICAL,
            &EndpointType::Ollama,
            &[],
        );
        assert_eq!(selected_mapped, OLLAMA_ALIAS);
    }

    #[test]
    fn rewrite_payload_model_for_endpoint_follows_endpoint_list_order() {
        let payload = json!({
            "model": CANONICAL,
            "messages": [{"role": "user", "content": "hello"}]
        });
        let endpoint_models = vec![
            endpoint_model(OLLAMA_ALIAS, Some(CANONICAL)),
            endpoint_model(CANONICAL, Some(CANONICAL)),
        ];

        let rewritten = rewrite_payload_model_for_endpoint(
            payload,
            CANONICAL,
            &EndpointType::Ollama,
            &endpoint_models,
        );

        assert_eq!(rewritten["model"], OLLAMA_ALIAS);
    }

    #[test]
    fn rewrite_payload_model_for_endpoint_replaces_canonical_model() {
        let payload = json!({
            "model": "openai/gpt-oss-20b",
            "messages": [{"role": "user", "content": "hello"}]
        });

        let endpoint_models = vec![endpoint_model("gpt-oss:20b", Some("openai/gpt-oss-20b"))];
        let rewritten = rewrite_payload_model_for_endpoint(
            payload,
            "openai/gpt-oss-20b",
            &EndpointType::Ollama,
            &endpoint_models,
        );
        assert_eq!(rewritten["model"], "gpt-oss:20b");
    }

    #[test]
    fn rewrite_payload_model_for_endpoint_leaves_alias_input_unchanged() {
        let payload = json!({
            "model": "gpt-oss:20b",
            "messages": [{"role": "user", "content": "hello"}]
        });

        let endpoint_models = vec![endpoint_model("gpt-oss:20b", Some("openai/gpt-oss-20b"))];
        let rewritten = rewrite_payload_model_for_endpoint(
            payload.clone(),
            "openai/gpt-oss-20b",
            &EndpointType::Ollama,
            &endpoint_models,
        );
        assert_eq!(rewritten, payload);
    }

    #[test]
    fn rewrite_payload_model_for_endpoint_prefers_selected_endpoint_alias() {
        let payload = json!({
            "model": "Qwen/Qwen3.5-35B-A3B",
            "messages": [{"role": "user", "content": "hello"}]
        });
        let endpoint_models = vec![endpoint_model(
            "qwen/qwen3.5-35b-a3b:2",
            Some("Qwen/Qwen3.5-35B-A3B"),
        )];

        let rewritten = rewrite_payload_model_for_endpoint(
            payload,
            "Qwen/Qwen3.5-35B-A3B",
            &EndpointType::LmStudio,
            &endpoint_models,
        );

        assert_eq!(rewritten["model"], "qwen/qwen3.5-35b-a3b:2");
    }

    #[test]
    fn rewrite_payload_model_for_endpoint_keeps_requested_alias_if_endpoint_has_it() {
        let payload = json!({
            "model": "qwen3.5-35b-a3b",
            "messages": [{"role": "user", "content": "hello"}]
        });
        let endpoint_models = vec![endpoint_model(
            "qwen3.5-35b-a3b",
            Some("Qwen/Qwen3.5-35B-A3B"),
        )];

        let rewritten = rewrite_payload_model_for_endpoint(
            payload.clone(),
            "Qwen/Qwen3.5-35B-A3B",
            &EndpointType::LmStudio,
            &endpoint_models,
        );

        assert_eq!(rewritten, payload);
    }
    /// #1059: 同じ正規名を指す行が混在するとき、画像入力の要求は画像対応の行の名前で送る。
    #[test]
    fn required_api_prefers_the_endpoint_model_that_supports_it() {
        let text_only = endpoint_model("acme-vision-a", Some("Acme/Vision-Model"));
        let mut vision = endpoint_model("acme-vision-b", Some("Acme/Vision-Model"));
        vision.supported_apis.push(SupportedAPI::ImageInput);
        let models = vec![text_only, vision];
        let resolve = |required_api| {
            resolve_runtime_model_name_for_endpoint_and_api(
                "Acme/Vision-Model",
                "Acme/Vision-Model",
                &EndpointType::OpenaiCompatible,
                &models,
                required_api,
            )
        };

        assert_eq!(resolve(Some(SupportedAPI::ImageInput)), "acme-vision-b");
        // 必須の API が無い要求は、従来どおり一覧の先頭の一致行を使う。
        assert_eq!(resolve(None), "acme-vision-a");
        // 対応する行が1つも無ければ、従来どおり先頭の一致行に戻る。
        assert_eq!(resolve(Some(SupportedAPI::Embeddings)), "acme-vision-a");
    }
}
