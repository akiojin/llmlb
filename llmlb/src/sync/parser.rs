//! モデル一覧レスポンスパーサー
//!
//! OpenAI形式とOllama形式の両方をパース

use crate::sync::capabilities::{
    capability_from_supported_api, normalize_capability_name, push_unique_api,
    push_unique_capability, supported_apis_from_capabilities,
};
use crate::types::endpoint::SupportedAPI;

/// パースされたモデル情報
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedModel {
    /// モデルID/名前
    pub id: String,
    /// Upstream-reported capabilities such as chat, embeddings, or image_input.
    pub capabilities: Option<Vec<String>>,
    /// Upstream-reported API surfaces.
    pub supported_apis: Vec<SupportedAPI>,
    /// 一覧が画像入力への非対応を明示したか。申告が無い場合は false（#1059）。
    pub denies_image_input: bool,
}

/// レスポンスの形式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseFormat {
    /// OpenAI形式: `{"data": [...]}`
    OpenAi,
    /// Ollama形式: `{"models": [...]}`
    Ollama,
    /// 不明な形式
    Unknown,
}

/// JSONレスポンスをパースしてモデル一覧を抽出
///
/// OpenAI形式とOllama形式の両方に対応
///
/// # Examples
///
/// ```
/// use llmlb::sync::parser::parse_models_response;
///
/// // OpenAI形式
/// let json = r#"{"data": [{"id": "gpt-4"}, {"id": "gpt-3.5-turbo"}]}"#;
/// let value: serde_json::Value = serde_json::from_str(json).unwrap();
/// let (models, format) = parse_models_response(&value);
/// assert_eq!(models.len(), 2);
///
/// // Ollama形式
/// let json = r#"{"models": [{"name": "llama3"}, {"model": "mistral"}]}"#;
/// let value: serde_json::Value = serde_json::from_str(json).unwrap();
/// let (models, format) = parse_models_response(&value);
/// assert_eq!(models.len(), 2);
/// ```
pub fn parse_models_response(json: &serde_json::Value) -> (Vec<ParsedModel>, ResponseFormat) {
    // OpenAI形式を試す
    if let Some(data) = json.get("data").and_then(|d| d.as_array()) {
        // llama.cpp は `data` と並べて Ollama 形式の `models` も返し、
        // 能力（"multimodal" 等）は `models` 側でだけ申告する（#1059）。
        let companions = json.get("models").and_then(|m| m.as_array());
        let models = data
            .iter()
            .filter_map(|model| {
                let id = model.get("id").and_then(|id| id.as_str())?;
                let companion = companions.and_then(|items| {
                    items
                        .iter()
                        .find(|item| item.get("name").and_then(|name| name.as_str()) == Some(id))
                });
                Some(parsed_model_from_value(id, model, companion))
            })
            .collect();
        return (models, ResponseFormat::OpenAi);
    }

    // Ollama形式を試す
    if let Some(models_array) = json.get("models").and_then(|m| m.as_array()) {
        let models = models_array
            .iter()
            .filter_map(|model| {
                // nameを優先、なければmodelを使用
                let id = model
                    .get("name")
                    .and_then(|n| n.as_str())
                    .or_else(|| model.get("model").and_then(|m| m.as_str()))
                    .or_else(|| model.get("key").and_then(|m| m.as_str()))
                    .or_else(|| model.get("id").and_then(|m| m.as_str()));
                let id = id.filter(|s| !s.is_empty())?;
                Some(parsed_model_from_value(id, model, None))
            })
            .collect();
        return (models, ResponseFormat::Ollama);
    }

    // どちらにも該当しない
    (Vec::new(), ResponseFormat::Unknown)
}

fn parsed_model_from_value(
    id: &str,
    model: &serde_json::Value,
    companion: Option<&serde_json::Value>,
) -> ParsedModel {
    let mut capabilities = extract_capabilities(model);
    for capability in companion.map(extract_capabilities).unwrap_or_default() {
        push_unique_capability(&mut capabilities, &capability);
    }
    let mut supported_apis = extract_supported_apis(model);

    for api in supported_apis.clone() {
        if let Some(capability) = capability_from_supported_api(api) {
            push_unique_capability(&mut capabilities, capability);
        }
    }
    for api in supported_apis_from_capabilities(&capabilities) {
        push_unique_api(&mut supported_apis, api);
    }
    supported_apis.sort_by_key(|api| api.as_str());
    capabilities.sort();

    ParsedModel {
        id: id.to_string(),
        // 同じ応答の中に対応の申告があれば、そちらを優先する。
        denies_image_input: !supported_apis.contains(&SupportedAPI::ImageInput)
            && denies_image_input(model),
        capabilities: (!capabilities.is_empty()).then_some(capabilities),
        supported_apis,
    }
}

/// 上流が画像入力を真偽値で申告するときのキー。
const IMAGE_INPUT_FLAGS: [&str; 3] = ["vision", "supports_vision", "image_input"];

/// 一覧が画像入力への非対応を `false` で明示しているか（#1059）。
///
/// LM Studio は `capabilities.vision` に真偽値を必ず載せる。申告が無い場合とは
/// 区別し、明示された `false` だけを非対応として扱う。
fn denies_image_input(model: &serde_json::Value) -> bool {
    let denied = |value: &serde_json::Value| value.as_bool() == Some(false);
    let denied_by_flag = IMAGE_INPUT_FLAGS
        .iter()
        .any(|key| model.get(key).is_some_and(denied));
    let denied_by_capability = model
        .get("capabilities")
        .and_then(|value| value.as_object())
        .is_some_and(|capabilities| {
            capabilities.iter().any(|(key, value)| {
                normalize_capability_name(key) == Some("image_input") && denied(value)
            })
        });
    denied_by_flag || denied_by_capability
}

fn extract_capabilities(model: &serde_json::Value) -> Vec<String> {
    let mut capabilities = Vec::new();
    if let Some(value) = model.get("capabilities") {
        collect_capabilities(value, &mut capabilities);
    }
    for key in IMAGE_INPUT_FLAGS {
        if model.get(key).and_then(|value| value.as_bool()) == Some(true) {
            push_unique_capability(&mut capabilities, key);
        }
    }
    // Strata（OpenRouter 形式）は入力の種類で画像対応を申告する（#1059）。
    let accepts_images = model
        .pointer("/architecture/input_modalities")
        .and_then(|value| value.as_array())
        .is_some_and(|items| items.iter().any(|item| item.as_str() == Some("image")));
    if accepts_images {
        push_unique_capability(&mut capabilities, "image_input");
    }
    capabilities
}

fn collect_capabilities(value: &serde_json::Value, capabilities: &mut Vec<String>) {
    if let Some(items) = value.as_array() {
        for item in items {
            if let Some(capability) = item.as_str() {
                push_unique_capability(capabilities, capability);
            }
        }
        return;
    }

    if let Some(object) = value.as_object() {
        for (key, enabled) in object {
            if enabled.as_bool() == Some(false) || enabled.is_null() {
                continue;
            }
            if enabled.as_bool() == Some(true)
                || enabled.is_object()
                || enabled.is_array()
                || enabled.is_string()
            {
                push_unique_capability(capabilities, key);
            }
        }
    }
}

fn extract_supported_apis(model: &serde_json::Value) -> Vec<SupportedAPI> {
    let mut apis = Vec::new();
    let Some(items) = model
        .get("supported_apis")
        .and_then(|value| value.as_array())
    else {
        return apis;
    };
    for item in items {
        let Some(api) = item.as_str().and_then(SupportedAPI::from_api_str) else {
            continue;
        };
        push_unique_api(&mut apis, api);
    }
    apis
}

/// レスポンス形式を検出
pub fn detect_format(json: &serde_json::Value) -> ResponseFormat {
    if json.get("data").and_then(|d| d.as_array()).is_some() {
        ResponseFormat::OpenAi
    } else if json.get("models").and_then(|m| m.as_array()).is_some() {
        ResponseFormat::Ollama
    } else {
        ResponseFormat::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_parse_openai_format() {
        let json = json!({
            "object": "list",
            "data": [
                {"id": "gpt-4", "object": "model", "created": 1234567890},
                {"id": "gpt-3.5-turbo", "object": "model", "created": 1234567890}
            ]
        });

        let (models, format) = parse_models_response(&json);
        assert_eq!(format, ResponseFormat::OpenAi);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gpt-4");
        assert_eq!(models[1].id, "gpt-3.5-turbo");
    }

    #[test]
    fn test_parse_openai_model_preserves_vision_capability() {
        let json = serde_json::json!({
            "data": [{
                "id": "qwen/qwen3-vl-30b",
                "object": "model",
                "capabilities": {
                    "chat_completion": true,
                    "vision": true
                }
            }]
        });

        let (models, format) = parse_models_response(&json);

        assert_eq!(format, ResponseFormat::OpenAi);
        assert_eq!(models.len(), 1);
        assert_eq!(
            models[0].capabilities.as_deref(),
            Some(&["chat".to_string(), "image_input".to_string()][..])
        );
        assert!(models[0]
            .supported_apis
            .contains(&crate::types::endpoint::SupportedAPI::ImageInput));
    }

    #[test]
    fn test_parse_ollama_format() {
        let json = json!({
            "models": [
                {"name": "llama3:latest", "model": "llama3:latest", "size": 123456},
                {"name": "mistral:7b", "model": "mistral:7b", "size": 789012}
            ]
        });

        let (models, format) = parse_models_response(&json);
        assert_eq!(format, ResponseFormat::Ollama);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "llama3:latest");
        assert_eq!(models[1].id, "mistral:7b");
    }

    #[test]
    fn test_parse_ollama_model_field_fallback() {
        // nameがなくmodelのみの場合
        let json = json!({
            "models": [
                {"model": "codellama:7b"}
            ]
        });

        let (models, format) = parse_models_response(&json);
        assert_eq!(format, ResponseFormat::Ollama);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "codellama:7b");
    }

    /// #1059 AC-1: Strata（OpenRouter 形式）は入力の種類で画像対応を申告する。
    #[test]
    fn test_parse_openai_model_reads_image_input_modality() {
        let json = json!({
            "data": [
                {
                    "id": "qwen4-35b-a3b-ultra",
                    "architecture": {
                        "input_modalities": ["text", "image"],
                        "output_modalities": ["text"]
                    }
                },
                {
                    "id": "text-only",
                    "architecture": {
                        "input_modalities": ["text"],
                        "output_modalities": ["text"]
                    }
                },
                {
                    "id": "image-generator",
                    "architecture": {
                        "input_modalities": ["text"],
                        "output_modalities": ["image"]
                    }
                }
            ]
        });

        let (models, _) = parse_models_response(&json);

        assert_eq!(models[0].capabilities, Some(vec!["image_input".into()]));
        assert_eq!(models[0].supported_apis, vec![SupportedAPI::ImageInput]);
        for model in &models[1..] {
            assert!(
                !model.supported_apis.contains(&SupportedAPI::ImageInput),
                "{} takes no image input",
                model.id
            );
        }
    }

    /// #1059 AC-1: llama.cpp は `data` と並ぶ `models` 側でだけ能力を申告する。
    #[test]
    fn test_parse_llamacpp_merges_capabilities_from_models_array() {
        let json = json!({
            "models": [
                {"name": "gemma-vision", "model": "gemma-vision", "capabilities": ["completion", "multimodal"]},
                {"name": "plain", "model": "plain", "capabilities": ["completion"]}
            ],
            "object": "list",
            "data": [
                {"id": "gemma-vision", "object": "model"},
                {"id": "plain", "object": "model"}
            ]
        });

        let (models, format) = parse_models_response(&json);

        assert_eq!(format, ResponseFormat::OpenAi);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].supported_apis, vec![SupportedAPI::ImageInput]);
        assert!(models[1].supported_apis.is_empty());
    }

    #[test]
    fn test_parse_lm_studio_models_key_and_vision_capability() {
        let json = json!({
            "models": [
                {
                    "type": "llm",
                    "key": "google/gemma-4-26b-a4b",
                    "capabilities": {
                        "vision": true,
                        "trained_for_tool_use": true
                    }
                }
            ]
        });

        let (models, format) = parse_models_response(&json);

        assert_eq!(format, ResponseFormat::Ollama);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "google/gemma-4-26b-a4b");
        assert_eq!(
            models[0].capabilities.as_deref(),
            Some(&["image_input".to_string()][..])
        );
        assert!(models[0].supported_apis.contains(&SupportedAPI::ImageInput));
    }

    /// #1059 AC-1: 一覧が `vision: false` と明示した場合だけを非対応の明示として扱い、
    /// 申告が無い場合とは区別する。
    #[test]
    fn test_parse_distinguishes_denied_image_input_from_unreported() {
        let json = json!({
            "models": [
                {"key": "denied", "capabilities": {"vision": false, "trained_for_tool_use": true}},
                {"key": "denied-flag", "vision": false},
                {"key": "unreported", "capabilities": {"trained_for_tool_use": true}},
                {"key": "no-capabilities"},
                {"key": "reported", "capabilities": {"vision": true}}
            ]
        });

        let (models, _) = parse_models_response(&json);
        let denied: Vec<(&str, bool)> = models
            .iter()
            .map(|model| (model.id.as_str(), model.denies_image_input))
            .collect();

        assert_eq!(
            denied,
            vec![
                ("denied", true),
                ("denied-flag", true),
                ("unreported", false),
                ("no-capabilities", false),
                ("reported", false),
            ]
        );
        for model in &models[..4] {
            assert!(
                !model.supported_apis.contains(&SupportedAPI::ImageInput),
                "{} reports no image input",
                model.id
            );
        }
    }

    #[test]
    fn test_parse_empty_data() {
        let json = json!({
            "data": []
        });

        let (models, format) = parse_models_response(&json);
        assert_eq!(format, ResponseFormat::OpenAi);
        assert!(models.is_empty());
    }

    #[test]
    fn test_parse_empty_models() {
        let json = json!({
            "models": []
        });

        let (models, format) = parse_models_response(&json);
        assert_eq!(format, ResponseFormat::Ollama);
        assert!(models.is_empty());
    }

    #[test]
    fn test_parse_unknown_format() {
        let json = json!({
            "results": []
        });

        let (models, format) = parse_models_response(&json);
        assert_eq!(format, ResponseFormat::Unknown);
        assert!(models.is_empty());
    }

    #[test]
    fn test_parse_skips_empty_ids() {
        let json = json!({
            "models": [
                {"name": "llama3"},
                {"name": ""},
                {"model": ""}
            ]
        });

        let (models, format) = parse_models_response(&json);
        assert_eq!(format, ResponseFormat::Ollama);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "llama3");
    }

    #[test]
    fn test_detect_format_openai() {
        let json = json!({"data": []});
        assert_eq!(detect_format(&json), ResponseFormat::OpenAi);
    }

    #[test]
    fn test_detect_format_ollama() {
        let json = json!({"models": []});
        assert_eq!(detect_format(&json), ResponseFormat::Ollama);
    }

    #[test]
    fn test_detect_format_unknown() {
        let json = json!({"other": []});
        assert_eq!(detect_format(&json), ResponseFormat::Unknown);
    }
}
