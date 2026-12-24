//! assistant subcommand
//!
//! Provides helper functionality previously available in the legacy MCP server as a CLI.

use anyhow::{anyhow, Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use once_cell::sync::Lazy;
use regex::Regex;
use reqwest::Url;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::time::timeout;

const STATUS_MARKER: &str = "__STATUS_CODE__";
const DEFAULT_ROUTER_URL: &str = "http://localhost:32768";
const DEFAULT_TIMEOUT_SECS: u64 = 30;
const MAX_TIMEOUT_SECS: u64 = 300;
const MIN_TIMEOUT_SECS: u64 = 1;

const LOCALHOST_HOSTNAMES: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

/// 値を取る `curl` の短いオプション（禁止しているものを除く）
const CURL_SHORT_OPTIONS_WITH_VALUE: &str = "ACDEFHPQTUXYbcdemrtwxyz";

static FORBIDDEN_OPTIONS: [&str; 22] = [
    "-o",
    "--output",
    "-O",
    "--remote-name",
    "-K",
    "--config",
    "-q",
    "--disable",
    "-u",
    "--user",
    "-n",
    "--netrc",
    "--netrc-file",
    "--netrc-optional",
    "--delegation",
    "--libcurl",
    "--trace",
    "--trace-ascii",
    "--trace-time",
    "--proto",
    "--proto-default",
    "--proto-redir",
];

static FORBIDDEN_PATTERNS: Lazy<Vec<Regex>> = Lazy::new(|| {
    vec![
        Regex::new(r"[;&|`]").expect("valid regex"),
        Regex::new(r"\$\(").expect("valid regex"),
        Regex::new(r"\$\{").expect("valid regex"),
        Regex::new(r">\s*[/~]").expect("valid regex"),
        Regex::new(r">>").expect("valid regex"),
        Regex::new(r"\|\s*\w+").expect("valid regex"),
        Regex::new(r"<\s*[/~]").expect("valid regex"),
        Regex::new(r"\\n").expect("valid regex"),
    ]
});

/// Arguments for the assistant subcommand
#[derive(Args, Debug, Clone)]
pub struct AssistantArgs {
    /// Assistant helper subcommand
    #[command(subcommand)]
    pub command: AssistantCommand,
}

/// Assistant subcommands
#[derive(Subcommand, Debug, Clone)]
pub enum AssistantCommand {
    /// Execute curl command with safety checks and optional auth injection
    Curl(CurlArgs),
    /// Print OpenAPI spec (JSON)
    Openapi(OpenApiArgs),
    /// Print API guide text
    Guide(GuideArgs),
}

/// Arguments for `assistant curl`
#[derive(Args, Debug, Clone)]
pub struct CurlArgs {
    /// curl command to execute
    #[arg(long)]
    pub command: String,

    /// Disable automatic auth header injection
    #[arg(long, default_value_t = false)]
    pub no_auto_auth: bool,

    /// Request timeout in seconds (1-300)
    #[arg(long)]
    pub timeout: Option<u64>,

    /// Output as JSON (compatible with automation)
    #[arg(long, default_value_t = false)]
    pub json: bool,
}

/// Arguments for `assistant openapi`
#[derive(Args, Debug, Clone)]
pub struct OpenApiArgs {
    /// Path to OpenAPI file (YAML/JSON)
    #[arg(long)]
    pub path: Option<PathBuf>,
}

/// Arguments for `assistant guide`
#[derive(Args, Debug, Clone)]
pub struct GuideArgs {
    /// Guide category
    #[arg(long, value_enum)]
    pub category: GuideCategory,
}

/// Guide categories
#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum GuideCategory {
    /// API overview and auth notes
    Overview,
    /// OpenAI-compatible /v1/* APIs
    #[value(name = "openai-compatible")]
    OpenAiCompatible,
    /// /api/endpoints APIs
    #[value(name = "endpoint-management")]
    EndpointManagement,
    /// /api/models/* APIs
    #[value(name = "model-management")]
    ModelManagement,
    /// /api/dashboard/* APIs
    Dashboard,
}

#[derive(Debug, Clone)]
struct AssistantConfig {
    router_url: Url,
    api_key: Option<String>,
    admin_api_key: Option<String>,
    jwt_token: Option<String>,
    openapi_path: Option<PathBuf>,
    default_timeout: u64,
}

impl AssistantConfig {
    fn from_env() -> Result<Self> {
        let router_url_raw =
            std::env::var("LLMLB_URL").unwrap_or_else(|_| DEFAULT_ROUTER_URL.to_string());
        let router_url = Url::parse(&router_url_raw)
            .with_context(|| format!("invalid LLMLB_URL: {router_url_raw}"))?;

        let default_timeout = std::env::var("LLMLB_TIMEOUT")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS);

        Ok(Self {
            router_url,
            api_key: std::env::var("LLMLB_API_KEY")
                .ok()
                .filter(|v| !v.is_empty()),
            admin_api_key: std::env::var("LLMLB_ADMIN_API_KEY")
                .ok()
                .filter(|v| !v.is_empty()),
            jwt_token: std::env::var("LLMLB_JWT_TOKEN")
                .ok()
                .filter(|v| !v.is_empty()),
            openapi_path: std::env::var("LLMLB_OPENAPI_PATH").ok().map(PathBuf::from),
            default_timeout,
        })
    }
}

#[derive(Debug, Serialize)]
struct CurlResult {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    status_code: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    duration_ms: u128,
    executed_command: String,
}

/// Execute an assistant command
pub async fn execute(command: &AssistantCommand) -> Result<()> {
    let config = AssistantConfig::from_env()?;
    match command {
        AssistantCommand::Curl(args) => execute_curl(args, &config).await,
        AssistantCommand::Openapi(args) => execute_openapi(args, &config),
        AssistantCommand::Guide(args) => execute_guide(args, &config),
    }
}

async fn execute_curl(args: &CurlArgs, config: &AssistantConfig) -> Result<()> {
    let start = Instant::now();
    let timeout_secs = args
        .timeout
        .unwrap_or(config.default_timeout)
        .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS);

    if let Err(reason) = sanitize_command(&args.command) {
        let result = CurlResult {
            success: false,
            status_code: None,
            body: None,
            error: Some(format!("Security violation: {reason}")),
            duration_ms: start.elapsed().as_millis(),
            executed_command: mask_sensitive(&args.command),
        };
        print_curl_result(&result, args.json)?;
        return Err(curl_failure_error(&result));
    }

    let Some(url) = extract_url(&args.command) else {
        let result = CurlResult {
            success: false,
            status_code: None,
            body: None,
            error: Some("Could not extract URL from curl command".to_string()),
            duration_ms: start.elapsed().as_millis(),
            executed_command: mask_sensitive(&args.command),
        };
        print_curl_result(&result, args.json)?;
        return Err(curl_failure_error(&result));
    };

    if let Err(reason) = validate_host(&url, &config.router_url) {
        let result = CurlResult {
            success: false,
            status_code: None,
            body: None,
            error: Some(reason),
            duration_ms: start.elapsed().as_millis(),
            executed_command: mask_sensitive(&args.command),
        };
        print_curl_result(&result, args.json)?;
        return Err(curl_failure_error(&result));
    }

    let command = if args.no_auto_auth {
        args.command.clone()
    } else {
        inject_auth_headers(&args.command, &url, config)
    };

    let exec_result = execute_curl_command(&command, timeout_secs).await;
    let duration_ms = start.elapsed().as_millis();

    let result = match exec_result {
        Ok((status_code, body, success)) => CurlResult {
            success,
            status_code,
            body,
            error: None,
            duration_ms,
            executed_command: mask_sensitive(&command),
        },
        Err(error) => CurlResult {
            success: false,
            status_code: None,
            body: None,
            error: Some(error.to_string()),
            duration_ms,
            executed_command: mask_sensitive(&command),
        },
    };

    print_curl_result(&result, args.json)?;
    if !result.success {
        return Err(curl_failure_error(&result));
    }

    Ok(())
}

fn execute_openapi(args: &OpenApiArgs, config: &AssistantConfig) -> Result<()> {
    let json_value = load_openapi_value(args.path.as_ref(), config.openapi_path.as_ref());
    let text = serde_json::to_string_pretty(&json_value)?;
    println!("{text}");
    Ok(())
}

fn execute_guide(args: &GuideArgs, config: &AssistantConfig) -> Result<()> {
    let text = match args.category {
        GuideCategory::Overview => overview_guide(config.router_url.as_str()),
        GuideCategory::OpenAiCompatible => openai_guide(config.router_url.as_str()),
        GuideCategory::EndpointManagement => endpoint_management_guide(config.router_url.as_str()),
        GuideCategory::ModelManagement => model_management_guide(config.router_url.as_str()),
        GuideCategory::Dashboard => dashboard_guide(config.router_url.as_str()),
    };
    println!("{text}");
    Ok(())
}

fn print_curl_result(result: &CurlResult, as_json: bool) -> Result<()> {
    if as_json {
        println!("{}", serde_json::to_string_pretty(result)?);
        return Ok(());
    }

    if result.success {
        if let Some(status) = result.status_code {
            println!("Success (HTTP {status}, {} ms)", result.duration_ms);
        } else {
            println!("Success ({} ms)", result.duration_ms);
        }
    } else {
        let message = result.error.as_deref().unwrap_or("unknown error");
        println!("Error: {message}");
    }

    if let Some(body) = &result.body {
        match body {
            Value::String(text) => println!("{text}"),
            _ => println!("{}", serde_json::to_string_pretty(body)?),
        }
    }

    Ok(())
}

fn curl_failure_error(result: &CurlResult) -> anyhow::Error {
    if let Some(message) = result.error.as_deref() {
        return anyhow!(message.to_string());
    }

    if let Some(status_code) = result.status_code {
        return anyhow!(format!(
            "HTTP request failed with status code {status_code}"
        ));
    }

    anyhow!("assistant curl command failed")
}

fn sanitize_command(command: &str) -> std::result::Result<(), String> {
    let trimmed = command.trim();

    if !(trimmed.starts_with("curl ") || trimmed == "curl") {
        return Err("Command must start with \"curl \"".to_string());
    }

    for pattern in FORBIDDEN_PATTERNS.iter() {
        if pattern.is_match(trimmed) {
            return Err("Forbidden pattern detected: potential shell injection".to_string());
        }
    }

    let tokens = tokenize(trimmed)?;
    for token in &tokens {
        if let Some(opt) = find_forbidden_option(token) {
            return Err(format!("Forbidden option: {opt}"));
        }
    }

    Ok(())
}

/// 引数が禁止オプションの指定になっていれば、そのオプションを返す。
///
/// どの引数が直前のオプションの値かは判別せず、全ての引数を調べる。
fn find_forbidden_option(token: &str) -> Option<&'static str> {
    if let Some(long) = token.strip_prefix("--") {
        // 古い curl は、一意に決まる長いオプションの省略形（`--outpu` など）も受け付ける
        let name = long.split('=').next().unwrap_or_default();
        return FORBIDDEN_OPTIONS.into_iter().find(|opt| {
            opt.strip_prefix("--")
                .is_some_and(|opt| !name.is_empty() && opt.starts_with(name))
        });
    }

    // 短いオプションは `-so file` のようにまとめて書ける。値を取るものに当たったら、
    // 残りはその値なので調べない
    for flag in token.strip_prefix('-')?.chars() {
        let forbidden = FORBIDDEN_OPTIONS.into_iter().find(|opt| {
            opt.strip_prefix('-')
                .is_some_and(|opt| opt.chars().eq([flag]))
        });
        if forbidden.is_some() {
            return forbidden;
        }
        if CURL_SHORT_OPTIONS_WITH_VALUE.contains(flag) {
            break;
        }
    }
    None
}

fn extract_url(command: &str) -> Option<String> {
    let tokens = tokenize(command).ok()?;
    let no_value_long_options: HashSet<&str> = [
        "--compressed",
        "--silent",
        "-s",
        "-S",
        "-i",
        "--include",
        "-v",
        "--verbose",
        "-L",
        "--location",
    ]
    .into_iter()
    .collect();

    let mut skip_next = false;
    for token in tokens {
        if skip_next {
            skip_next = false;
            continue;
        }

        if token.starts_with('-') && !token.starts_with("--") && token.len() == 2 {
            skip_next = true;
            continue;
        }

        if token.starts_with("--")
            && !token.contains('=')
            && !no_value_long_options.contains(token.as_str())
        {
            skip_next = true;
            continue;
        }

        if !token.starts_with('-')
            && token != "curl"
            && (token.starts_with("http://") || token.starts_with("https://"))
        {
            return Some(token);
        }
    }

    None
}

fn validate_host(target_url: &str, router_url: &Url) -> std::result::Result<(), String> {
    let url = Url::parse(target_url).map_err(|_| format!("Invalid URL: {target_url}"))?;

    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(format!(
                "Invalid protocol: {other}. Only http/https allowed."
            ));
        }
    }

    if let Some(host) = url.host_str() {
        if LOCALHOST_HOSTNAMES.iter().any(|name| name == &host) {
            return Ok(());
        }
    }

    let allowed_host = host_with_optional_port(router_url)
        .ok_or_else(|| "Failed to resolve allowed router host".to_string())?;
    let target_host =
        host_with_optional_port(&url).ok_or_else(|| format!("Invalid URL: {target_url}"))?;

    if target_host != allowed_host {
        return Err(format!(
            "Host not allowed: {target_host}. Allowed: {allowed_host}, {}, {}, {}",
            LOCALHOST_HOSTNAMES[0], LOCALHOST_HOSTNAMES[1], LOCALHOST_HOSTNAMES[2]
        ));
    }

    Ok(())
}

fn host_with_optional_port(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    let value = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };
    Some(value)
}

fn safe_pathname(url: &str) -> String {
    Url::parse(url)
        .map(|parsed| parsed.path().to_string())
        .unwrap_or_else(|_| url.to_string())
}

fn inject_auth_headers(command: &str, url: &str, config: &AssistantConfig) -> String {
    if command.contains("Authorization:")
        || command.contains("X-API-Key:")
        || command.contains("X-Node-Token:")
    {
        return command.to_string();
    }

    let pathname = safe_pathname(url);
    let is_auth_endpoint = pathname.starts_with("/api/auth/");
    let is_management_endpoint = pathname.starts_with("/api/");
    let is_inference_endpoint = pathname.starts_with("/v1/");

    let auth_header = if is_auth_endpoint {
        config
            .jwt_token
            .as_ref()
            .map(|token| format!("-H \"Authorization: Bearer {token}\""))
    } else if is_management_endpoint {
        config
            .admin_api_key
            .as_ref()
            .map(|key| format!("-H \"X-API-Key: {key}\""))
            .or_else(|| {
                config
                    .jwt_token
                    .as_ref()
                    .map(|token| format!("-H \"Authorization: Bearer {token}\""))
            })
            .or_else(|| {
                config
                    .api_key
                    .as_ref()
                    .map(|key| format!("-H \"X-API-Key: {key}\""))
            })
    } else if is_inference_endpoint {
        config
            .api_key
            .as_ref()
            .map(|key| format!("-H \"X-API-Key: {key}\""))
            .or_else(|| {
                config
                    .admin_api_key
                    .as_ref()
                    .map(|key| format!("-H \"X-API-Key: {key}\""))
            })
    } else {
        None
    };

    match auth_header {
        Some(header) => command.replacen("curl ", &format!("curl {header} "), 1),
        None => command.to_string(),
    }
}

async fn execute_curl_command(
    command: &str,
    timeout_secs: u64,
) -> Result<(Option<u16>, Option<Value>, bool)> {
    let mut args = parse_curl_args(command)?;
    args.push("-s".to_string());
    args.push("-S".to_string());
    args.push("-w".to_string());
    args.push(format!("\\n{STATUS_MARKER}:%{{http_code}}"));

    let child = Command::new("curl")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to spawn curl")?;

    let output = timeout(Duration::from_secs(timeout_secs), child.wait_with_output())
        .await
        .map_err(|_| anyhow!("curl timed out after {timeout_secs} seconds"))?
        .context("failed to read curl output")?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() && stdout.trim().is_empty() {
        let message = if stderr.is_empty() {
            format!("curl exited with status {}", output.status)
        } else {
            stderr
        };
        return Err(anyhow!(message));
    }

    let (status_code, body_text) = split_status_and_body(&stdout);
    let parsed_body = if body_text.trim().is_empty() {
        None
    } else if let Ok(value) = serde_json::from_str::<Value>(body_text.trim()) {
        Some(value)
    } else {
        Some(Value::String(body_text.trim().to_string()))
    };

    let success = status_code
        .map(|code| (200..=299).contains(&code))
        .unwrap_or(false);

    Ok((status_code, parsed_body, success))
}

fn split_status_and_body(stdout: &str) -> (Option<u16>, String) {
    let marker = format!("{STATUS_MARKER}:");
    let Some(index) = stdout.rfind(&marker) else {
        return (None, stdout.trim().to_string());
    };

    let body = stdout[..index].trim().to_string();
    let status_text = stdout[index + marker.len()..].trim();
    let status = status_text.parse::<u16>().ok();
    (status, body)
}

fn parse_curl_args(command: &str) -> Result<Vec<String>> {
    let tokens = tokenize(command).map_err(|reason| anyhow!(reason))?;
    if tokens.is_empty() || tokens[0] != "curl" {
        return Err(anyhow!("command must start with curl"));
    }
    Ok(tokens.into_iter().skip(1).collect())
}

/// コマンド文字列を、シェルと同じ規則で引数に分ける。
///
/// 検査（`sanitize_command`、`extract_url`）と実行（`parse_curl_args`）の両方で使い、
/// 検査した内容と `curl` に渡す内容がずれないようにする。
fn tokenize(command: &str) -> std::result::Result<Vec<String>, String> {
    // `shlex` は、空白に続く行末の `\` を空の引数として残す。`curl` は空の URL として
    // 扱って失敗するため、複数行に分けたコマンドは先に 1 行へつなぐ
    static LINE_CONTINUATION: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(\s)\\\r?\n").expect("valid regex"));
    let command = LINE_CONTINUATION.replace_all(command, "$1");

    shlex::split(&command).ok_or_else(|| "Unclosed quote or trailing backslash".to_string())
}

fn mask_sensitive(command: &str) -> String {
    static BEARER_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r#"Bearer\s+[^\s"']+"#).expect("valid regex"));
    static API_KEY_HEADER_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r#"X-API-Key:\s*[^\s"']+"#).expect("valid regex"));
    static NODE_TOKEN_HEADER_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r#"X-Node-Token:\s*[^\s"']+"#).expect("valid regex"));
    static SK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"sk_[A-Za-z0-9]+").expect("valid regex"));
    static NT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"nt_[A-Za-z0-9-]+").expect("valid regex"));

    let masked = BEARER_RE.replace_all(command, "Bearer ***");
    let masked = API_KEY_HEADER_RE.replace_all(&masked, "X-API-Key: ***");
    let masked = NODE_TOKEN_HEADER_RE.replace_all(&masked, "X-Node-Token: ***");
    let masked = SK_RE.replace_all(&masked, "sk_***");
    NT_RE.replace_all(&masked, "nt_***").to_string()
}

fn load_openapi_value(path: Option<&PathBuf>, env_path: Option<&PathBuf>) -> Value {
    let mut candidates = Vec::new();

    if let Some(path) = path {
        candidates.push(path.clone());
    }

    if let Some(path) = env_path {
        candidates.push(path.clone());
    }

    // Backward-compatible default: search docs/openapi.yaml from cwd to ancestors.
    if candidates.is_empty() {
        if let Some(path) = find_openapi_in_ancestors(
            std::env::current_dir()
                .ok()
                .as_deref()
                .unwrap_or(Path::new(".")),
        ) {
            candidates.push(path);
        }
    }

    for candidate in candidates {
        if candidate.exists() {
            if let Ok(content) = std::fs::read_to_string(&candidate) {
                if let Ok(json_value) = serde_json::from_str::<Value>(&content) {
                    return json_value;
                }

                if let Ok(yaml_value) = serde_yaml::from_str::<serde_yaml::Value>(&content) {
                    if let Ok(json_value) = serde_json::to_value(yaml_value) {
                        return json_value;
                    }
                }
            }
        }
    }

    default_openapi_spec()
}

fn find_openapi_in_ancestors(start: &Path) -> Option<PathBuf> {
    for dir in start.ancestors() {
        let candidate = dir.join("docs").join("openapi.yaml");
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn default_openapi_spec() -> Value {
    json!({
      "openapi": "3.1.0",
      "info": {
        "title": "llmlb API",
        "version": "0.1.0",
        "description": "OpenAI-compatible endpoints with optional cloud routing by model prefix (openai:/google:/anthropic:)."
      },
      "servers": [{ "url": "http://localhost:32768" }],
      "paths": {
        "/v1/chat/completions": {
          "post": {
            "summary": "Chat completion (local or cloud depending on model prefix)",
            "requestBody": {
              "required": true,
              "content": {
                "application/json": {
                  "schema": { "$ref": "#/components/schemas/ChatRequest" }
                }
              }
            },
            "responses": {
              "200": {
                "description": "Chat completion response",
                "content": {
                  "application/json": {
                    "schema": { "$ref": "#/components/schemas/ChatResponse" }
                  }
                }
              }
            }
          }
        },
        "/v1/models": {
          "get": {
            "summary": "List available models",
            "responses": {
              "200": { "description": "List of models" }
            }
          }
        },
        "/v1/embeddings": {
          "post": {
            "summary": "Generate embeddings",
            "requestBody": {
              "required": true,
              "content": {
                "application/json": {
                  "schema": { "$ref": "#/components/schemas/EmbeddingRequest" }
                }
              }
            }
          }
        },
        "/api/auth/login": {
          "post": { "summary": "Login (sets HttpOnly cookie for the dashboard)" }
        },
        "/api/auth/me": {
          "get": { "summary": "Get current user session" }
        },
        "/api/endpoints": {
          "get": { "summary": "List endpoints" },
          "post": { "summary": "Create endpoint" }
        },
        "/api/endpoints/{id}": {
          "get": { "summary": "Get endpoint detail" },
          "put": { "summary": "Update endpoint" },
          "delete": { "summary": "Delete endpoint" }
        },
        "/api/dashboard/overview": {
          "get": { "summary": "Get dashboard overview" }
        },
        "/api/dashboard/stats": {
          "get": { "summary": "Get dashboard statistics" }
        },
        "/api/models/register": {
          "post": { "summary": "Register a model (admin only)" }
        }
      },
      "components": {
        "schemas": {
          "ChatRequest": {
            "type": "object",
            "properties": {
              "model": { "type": "string", "example": "openai:gpt-4o" },
              "messages": {
                "type": "array",
                "items": { "$ref": "#/components/schemas/ChatMessage" }
              },
              "stream": { "type": "boolean" }
            },
            "required": ["model", "messages"]
          },
          "ChatMessage": {
            "type": "object",
            "properties": {
              "role": { "type": "string", "enum": ["system", "user", "assistant"] },
              "content": { "type": "string" }
            },
            "required": ["role", "content"]
          },
          "ChatResponse": {
            "type": "object",
            "properties": {
              "id": { "type": "string" },
              "model": { "type": "string" },
              "choices": {
                "type": "array",
                "items": { "$ref": "#/components/schemas/ChatChoice" }
              }
            }
          },
          "ChatChoice": {
            "type": "object",
            "properties": {
              "index": { "type": "integer" },
              "message": { "$ref": "#/components/schemas/ChatMessage" },
              "finish_reason": { "type": "string" }
            }
          },
          "EmbeddingRequest": {
            "type": "object",
            "properties": {
              "model": { "type": "string" },
              "input": { "oneOf": [{ "type": "string" }, { "type": "array" }] }
            },
            "required": ["model", "input"]
          }
        }
      }
    })
}

fn overview_guide(router_url: &str) -> String {
    format!(
        "# llmlb API Overview\n\n## Base URL\n\n```\n{router_url}\n```\n\n## API Categories\n\n| Category | Base Path | Notes |\n|----------|-----------|-------|\n| OpenAI-Compatible | /v1/* | Inference APIs. Requires an API key with `api` scope. |\n| Management | /api/* | Endpoint/model/dashboard/admin APIs. Prefer an API key with `admin` scope. |\n| Dashboard UI | /dashboard | Browser UI. Uses HttpOnly cookies after login. |\n\n## Authentication\n\n### API Key Authentication (recommended for programmatic access)\n\n**Header**: `X-API-Key: sk_xxx` (or `Authorization: Bearer sk_xxx`)\n\nScopes (examples):\n- `api`: /v1/* inference endpoints\n- `admin`: /api/* management endpoints\n\nThis CLI can auto-inject:\n- `LLMLB_API_KEY` for /v1/*\n- `LLMLB_ADMIN_API_KEY` for /api/* (preferred)\n\n### Dashboard Session (browser UI)\n\nThe dashboard uses **HttpOnly cookies** for JWT sessions. This CLI does not manage browser cookies.\nUse scoped API keys for automation."
    )
}

fn openai_guide(router_url: &str) -> String {
    format!(
        "# OpenAI-Compatible API (/v1/*)\n\n## Chat Completions\n\n**Endpoint**: POST {router_url}/v1/chat/completions\n\n```bash\ncurl -X POST {router_url}/v1/chat/completions \\\n  -H \"Content-Type: application/json\" \\\n  -H \"X-API-Key: YOUR_API_KEY\" \\\n  -d '{{\n    \"model\": \"llama3.2:3b\",\n    \"messages\": [\n      {{\"role\": \"system\", \"content\": \"You are a helpful assistant.\"}},\n      {{\"role\": \"user\", \"content\": \"Hello!\"}}\n    ],\n    \"stream\": false\n  }}'\n```\n\n## Cloud Routing (model prefix)\n\n```bash\ncurl -X POST {router_url}/v1/chat/completions \\\n  -H \"Content-Type: application/json\" \\\n  -H \"X-API-Key: YOUR_API_KEY\" \\\n  -d '{{\"model\": \"openai:gpt-4o\", \"messages\": [{{\"role\":\"user\",\"content\":\"Hello\"}}]}}'\n```\n\nSupported prefixes:\n- `openai:`\n- `google:`\n- `anthropic:`\n\n## List Models\n\n**Endpoint**: GET {router_url}/v1/models\n\n```bash\ncurl {router_url}/v1/models \\\n  -H \"X-API-Key: YOUR_API_KEY\"\n```\n\n## Embeddings\n\n**Endpoint**: POST {router_url}/v1/embeddings\n\n```bash\ncurl -X POST {router_url}/v1/embeddings \\\n  -H \"Content-Type: application/json\" \\\n  -H \"X-API-Key: YOUR_API_KEY\" \\\n  -d '{{\"model\": \"nomic-embed-text-v1.5\", \"input\": \"Hello world\"}}'\n```"
    )
}

fn endpoint_management_guide(router_url: &str) -> String {
    format!(
        "# Endpoint Management API (/api/endpoints)\n\n## List Endpoints\n\n**Endpoint**: GET {router_url}/api/endpoints\n\n```bash\ncurl {router_url}/api/endpoints \\\n  -H \"X-API-Key: ADMIN_API_KEY\"\n```\n\n## Create Endpoint\n\n**Endpoint**: POST {router_url}/api/endpoints\n\n```bash\ncurl -X POST {router_url}/api/endpoints \\\n  -H \"Content-Type: application/json\" \\\n  -H \"X-API-Key: ADMIN_API_KEY\" \\\n  -d '{{\n    \"name\": \"xllm-local\",\n    \"base_url\": \"http://127.0.0.1:8080\",\n    \"api_key\": null\n  }}'\n```\n\nNotes:\n- `endpoint_type` can be provided to override auto-detection (xllm/ollama/vllm/openai_compatible).\n- If omitted, llmlb will auto-detect the endpoint type (when reachable)."
    )
}

fn model_management_guide(router_url: &str) -> String {
    format!(
        "# Model Management API (/api/models/*)\n\n## List Models (management view)\n\n**Endpoint**: GET {router_url}/api/models/hub\n\n```bash\ncurl {router_url}/api/models/hub \\\n  -H \"X-API-Key: ADMIN_API_KEY\"\n```\n\n## Register Model (admin only)\n\n**Endpoint**: POST {router_url}/api/models/register\n\n```bash\ncurl -X POST {router_url}/api/models/register \\\n  -H \"Content-Type: application/json\" \\\n  -H \"X-API-Key: ADMIN_API_KEY\" \\\n  -d '{{\n    \"repo\": \"TheBloke/Llama-2-7B-GGUF\",\n    \"filename\": \"llama-2-7b.Q4_K_M.gguf\"\n  }}'\n```\n\n## Delete Model (admin only)\n\n**Endpoint**: DELETE {router_url}/api/models/:model_name\n\n```bash\ncurl -X DELETE {router_url}/api/models/gpt-oss-20b \\\n  -H \"X-API-Key: ADMIN_API_KEY\"\n```\n\nNote:\n- llmlb does not push binaries to runtimes. Runtimes fetch manifests and artifacts as needed."
    )
}

fn dashboard_guide(router_url: &str) -> String {
    format!(
        "# Dashboard API (/api/dashboard/*)\n\n## Overview\n\n**Endpoint**: GET {router_url}/api/dashboard/overview\n\n```bash\ncurl {router_url}/api/dashboard/overview \\\n  -H \"X-API-Key: ADMIN_API_KEY\"\n```\n\n## Stats\n\n**Endpoint**: GET {router_url}/api/dashboard/stats\n\n```bash\ncurl {router_url}/api/dashboard/stats \\\n  -H \"X-API-Key: ADMIN_API_KEY\"\n```\n\n## Request/Response History (API)\n\n**Endpoint**: GET {router_url}/api/dashboard/request-responses\n\n```bash\ncurl {router_url}/api/dashboard/request-responses \\\n  -H \"X-API-Key: ADMIN_API_KEY\"\n```\n\n## Router Logs\n\n**Endpoint**: GET {router_url}/api/dashboard/logs/lb\n\n```bash\ncurl {router_url}/api/dashboard/logs/lb \\\n  -H \"X-API-Key: ADMIN_API_KEY\"\n```"
    )
}

#[cfg(test)]
mod tests;
