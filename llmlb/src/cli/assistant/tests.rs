//! assistant サブコマンドの単体テスト

use super::*;

fn test_config(overrides: impl FnOnce(&mut AssistantConfig)) -> AssistantConfig {
    let mut config = AssistantConfig {
        router_url: Url::parse(DEFAULT_ROUTER_URL).expect("valid url"),
        api_key: None,
        admin_api_key: None,
        jwt_token: None,
        openapi_path: None,
        default_timeout: DEFAULT_TIMEOUT_SECS,
    };
    overrides(&mut config);
    config
}

#[test]
fn sanitize_accepts_valid_command() {
    assert!(sanitize_command("curl http://localhost:32768/v1/models").is_ok());
}

#[test]
fn sanitize_rejects_non_curl() {
    let error = sanitize_command("wget http://localhost").expect_err("must reject");
    assert!(error.contains("must start"));
}

#[test]
fn sanitize_rejects_forbidden_option() {
    let error = sanitize_command("curl --output=/tmp/file http://localhost:32768")
        .expect_err("must reject");
    assert!(error.contains("Forbidden option"));
}

#[test]
fn sanitize_rejects_shell_injection() {
    let error = sanitize_command("curl http://localhost:32768; rm -rf /").expect_err("must reject");
    assert!(error.contains("shell injection"));
}

#[test]
fn extract_url_reads_url_from_command() {
    let url = extract_url("curl -X POST http://localhost:32768/api/endpoints");
    assert_eq!(url.as_deref(), Some("http://localhost:32768/api/endpoints"));
}

#[test]
fn validate_host_accepts_localhost_any_port() {
    let router = Url::parse("http://localhost:32768").expect("valid");
    assert!(validate_host("http://localhost:3000/api", &router).is_ok());
    assert!(validate_host("http://127.0.0.1:9999/api", &router).is_ok());
}

#[test]
fn validate_host_rejects_external() {
    let router = Url::parse("http://localhost:32768").expect("valid");
    let error = validate_host("http://example.com/api", &router).expect_err("must reject");
    assert!(error.contains("Host not allowed"));
}

#[test]
fn validate_host_requires_exact_external_host_port() {
    let router = Url::parse("https://api.example.com:9000").expect("valid");
    assert!(validate_host("https://api.example.com:9000/v1/models", &router).is_ok());
    let error =
        validate_host("https://api.example.com:443/v1/models", &router).expect_err("must reject");
    assert!(error.contains("Host not allowed"));
}

#[test]
fn inject_auth_for_v1_uses_api_key() {
    let cfg = test_config(|c| c.api_key = Some("sk_api".to_string()));
    let out = inject_auth_headers(
        "curl http://localhost:32768/v1/models",
        "http://localhost:32768/v1/models",
        &cfg,
    );
    assert_eq!(
        out,
        "curl -H \"X-API-Key: sk_api\" http://localhost:32768/v1/models"
    );
}

#[test]
fn inject_auth_for_v1_falls_back_to_admin_key() {
    let cfg = test_config(|c| c.admin_api_key = Some("sk_admin".to_string()));
    let out = inject_auth_headers(
        "curl http://localhost:32768/v1/models",
        "http://localhost:32768/v1/models",
        &cfg,
    );
    assert_eq!(
        out,
        "curl -H \"X-API-Key: sk_admin\" http://localhost:32768/v1/models"
    );
}

#[test]
fn inject_auth_for_api_uses_admin_key() {
    let cfg = test_config(|c| c.admin_api_key = Some("sk_admin".to_string()));
    let out = inject_auth_headers(
        "curl http://localhost:32768/api/dashboard/overview",
        "http://localhost:32768/api/dashboard/overview",
        &cfg,
    );
    assert_eq!(
        out,
        "curl -H \"X-API-Key: sk_admin\" http://localhost:32768/api/dashboard/overview"
    );
}

#[test]
fn inject_auth_for_api_falls_back_to_jwt() {
    let cfg = test_config(|c| c.jwt_token = Some("jwt_legacy".to_string()));
    let out = inject_auth_headers(
        "curl http://localhost:32768/api/dashboard/overview",
        "http://localhost:32768/api/dashboard/overview",
        &cfg,
    );
    assert_eq!(
        out,
        "curl -H \"Authorization: Bearer jwt_legacy\" http://localhost:32768/api/dashboard/overview"
    );
}

#[test]
fn inject_auth_for_api_auth_prefers_jwt() {
    let cfg = test_config(|c| {
        c.admin_api_key = Some("sk_admin".to_string());
        c.jwt_token = Some("jwt_legacy".to_string());
    });
    let out = inject_auth_headers(
        "curl http://localhost:32768/api/auth/me",
        "http://localhost:32768/api/auth/me",
        &cfg,
    );
    assert_eq!(
        out,
        "curl -H \"Authorization: Bearer jwt_legacy\" http://localhost:32768/api/auth/me"
    );
}

#[test]
fn inject_auth_skips_if_header_exists() {
    let cfg = test_config(|c| c.api_key = Some("sk_api".to_string()));
    let cmd = "curl -H \"X-API-Key: already\" http://localhost:32768/v1/models";
    let out = inject_auth_headers(cmd, "http://localhost:32768/v1/models", &cfg);
    assert_eq!(out, cmd);
}

#[test]
fn mask_sensitive_replaces_tokens() {
    let cmd =
        "curl -H \"Authorization: Bearer abc\" -H \"X-API-Key: sk_123\" http://localhost:32768";
    let masked = mask_sensitive(cmd);
    assert!(masked.contains("Bearer ***"));
    assert!(masked.contains("X-API-Key: ***"));
    assert!(!masked.contains("sk_123"));
}

#[test]
fn split_status_and_body_parses_marker() {
    let (status, body) = split_status_and_body("{\"ok\":true}\n__STATUS_CODE__:200");
    assert_eq!(status, Some(200));
    assert_eq!(body, "{\"ok\":true}");
}

#[test]
fn load_openapi_falls_back_to_default() {
    let value = load_openapi_value(Some(&PathBuf::from("/tmp/not-found-openapi.yaml")), None);
    assert_eq!(value["openapi"], "3.1.0");
    assert!(value["paths"].is_object());
}

#[test]
fn find_openapi_in_ancestors_discovers_docs_file() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let nested = tmp.path().join("nested").join("deeper");
    std::fs::create_dir_all(&nested).expect("create nested");

    let docs_dir = tmp.path().join("docs");
    std::fs::create_dir_all(&docs_dir).expect("create docs");
    let openapi_path = docs_dir.join("openapi.yaml");
    std::fs::write(
        &openapi_path,
        r#"
openapi: 3.1.0
info:
  title: Test OpenAPI
  version: 1.0.0
paths: {}
"#,
    )
    .expect("write openapi");

    let found = find_openapi_in_ancestors(&nested).expect("must find docs/openapi.yaml");
    assert_eq!(found, openapi_path);
}

#[tokio::test]
async fn execute_curl_returns_err_for_invalid_command() {
    let cfg = test_config(|_| {});
    let args = CurlArgs {
        command: "wget http://localhost:32768/v1/models".to_string(),
        no_auto_auth: false,
        timeout: None,
        json: true,
    };

    let result = execute_curl(&args, &cfg).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn execute_curl_returns_err_for_disallowed_host() {
    let cfg = test_config(|_| {});
    let args = CurlArgs {
        command: "curl http://example.com/v1/models".to_string(),
        no_auto_auth: false,
        timeout: None,
        json: true,
    };

    let result = execute_curl(&args, &cfg).await;
    assert!(result.is_err());
}

#[test]
fn guide_contains_base_url() {
    let text = overview_guide("http://localhost:32768");
    assert!(text.contains("http://localhost:32768"));
    assert!(text.contains("API Categories"));
}

// --- additional coverage tests ---

#[test]
fn tokenize_simple() {
    let tokens = tokenize("curl http://localhost:32768/v1/models").unwrap();
    assert_eq!(tokens, vec!["curl", "http://localhost:32768/v1/models"]);
}

#[test]
fn tokenize_with_single_quotes() {
    let tokens = tokenize("curl -d '{\"key\":\"value\"}' http://localhost:32768").unwrap();
    assert_eq!(
        tokens,
        vec![
            "curl",
            "-d",
            "{\"key\":\"value\"}",
            "http://localhost:32768"
        ]
    );
}

#[test]
fn tokenize_with_double_quotes() {
    let tokens =
        tokenize("curl -H \"Content-Type: application/json\" http://localhost:32768").unwrap();
    assert_eq!(
        tokens,
        vec![
            "curl",
            "-H",
            "Content-Type: application/json",
            "http://localhost:32768"
        ]
    );
}

#[test]
fn tokenize_empty_string() {
    let tokens = tokenize("").unwrap();
    assert!(tokens.is_empty());
}

#[test]
fn tokenize_multiple_spaces() {
    let tokens = tokenize("curl    -s    http://localhost:32768").unwrap();
    assert_eq!(tokens, vec!["curl", "-s", "http://localhost:32768"]);
}

#[test]
fn sanitize_rejects_pipe_pattern() {
    let err = sanitize_command("curl http://localhost:32768 | grep ok").expect_err("must reject");
    assert!(err.contains("shell injection"));
}

#[test]
fn sanitize_rejects_backtick() {
    let err = sanitize_command("curl http://localhost:32768`id`").expect_err("must reject");
    assert!(err.contains("shell injection"));
}

#[test]
fn sanitize_rejects_dollar_paren() {
    let err = sanitize_command("curl http://localhost:32768$(whoami)").expect_err("must reject");
    assert!(err.contains("shell injection"));
}

#[test]
fn sanitize_rejects_output_option_short() {
    let err =
        sanitize_command("curl -o /tmp/file http://localhost:32768").expect_err("must reject");
    assert!(err.contains("Forbidden option"));
}

#[test]
fn sanitize_rejects_remote_name() {
    let err = sanitize_command("curl -O http://localhost:32768/file").expect_err("must reject");
    assert!(err.contains("Forbidden option"));
}

#[test]
fn sanitize_rejects_config_option() {
    let err =
        sanitize_command("curl -K /etc/curlrc http://localhost:32768").expect_err("must reject");
    assert!(err.contains("Forbidden option"));
}

#[test]
fn sanitize_rejects_redirect_pattern() {
    let err = sanitize_command("curl http://localhost:32768 >> /tmp/log").expect_err("must reject");
    assert!(err.contains("shell injection"));
}

#[test]
fn sanitize_accepts_curl_alone() {
    // "curl" alone (no URL) should still pass sanitization
    assert!(sanitize_command("curl").is_ok());
}

#[test]
fn extract_url_returns_none_for_no_url() {
    let url = extract_url("curl -X POST -d '{}'");
    assert!(url.is_none());
}

#[test]
fn extract_url_skips_flag_arguments() {
    let url = extract_url(
        "curl -X POST -H \"Content-Type: application/json\" http://localhost:32768/api/test",
    );
    assert_eq!(url.as_deref(), Some("http://localhost:32768/api/test"));
}

#[test]
fn extract_url_handles_https() {
    let url = extract_url("curl https://api.example.com/v1/models");
    assert_eq!(url.as_deref(), Some("https://api.example.com/v1/models"));
}

#[test]
fn extract_url_ignores_non_http_tokens() {
    let url = extract_url("curl ftp://example.com/file");
    assert!(url.is_none());
}

#[test]
fn validate_host_accepts_ipv6_localhost() {
    // IPv6 bracket notation matches via host_with_optional_port fallback
    let router = Url::parse("http://[::1]:32768").expect("valid");
    assert!(validate_host("http://[::1]:32768/api", &router).is_ok());
}

#[test]
fn validate_host_rejects_invalid_url() {
    let router = Url::parse("http://localhost:32768").expect("valid");
    let err = validate_host("not-a-url", &router).expect_err("must reject");
    assert!(err.contains("Invalid URL"));
}

#[test]
fn validate_host_rejects_invalid_scheme() {
    let router = Url::parse("http://localhost:32768").expect("valid");
    let err = validate_host("ftp://localhost:32768/api", &router).expect_err("must reject");
    assert!(err.contains("Invalid protocol"));
}

#[test]
fn host_with_optional_port_no_port() {
    let url = Url::parse("http://example.com").expect("valid");
    // http has default port 80 which is implicit
    let result = host_with_optional_port(&url);
    assert!(result.is_some());
    assert_eq!(result.unwrap(), "example.com");
}

#[test]
fn host_with_optional_port_explicit_port() {
    let url = Url::parse("http://example.com:9090").expect("valid");
    let result = host_with_optional_port(&url);
    assert_eq!(result.unwrap(), "example.com:9090");
}

#[test]
fn safe_pathname_valid_url() {
    let path = safe_pathname("http://localhost:32768/v1/chat/completions");
    assert_eq!(path, "/v1/chat/completions");
}

#[test]
fn safe_pathname_invalid_url_returns_input() {
    let path = safe_pathname("not-a-url");
    assert_eq!(path, "not-a-url");
}

#[test]
fn inject_auth_no_keys_configured() {
    let cfg = test_config(|_| {});
    let out = inject_auth_headers(
        "curl http://localhost:32768/v1/models",
        "http://localhost:32768/v1/models",
        &cfg,
    );
    // No keys configured, command unchanged
    assert_eq!(out, "curl http://localhost:32768/v1/models");
}

#[test]
fn inject_auth_skips_for_non_api_non_v1_path() {
    let cfg = test_config(|c| {
        c.api_key = Some("sk_api".to_string());
        c.admin_api_key = Some("sk_admin".to_string());
    });
    let out = inject_auth_headers(
        "curl http://localhost:32768/health",
        "http://localhost:32768/health",
        &cfg,
    );
    // Path is neither /api/ nor /v1/, no auth injection
    assert_eq!(out, "curl http://localhost:32768/health");
}

#[test]
fn inject_auth_for_api_falls_back_to_api_key() {
    let cfg = test_config(|c| c.api_key = Some("sk_api".to_string()));
    let out = inject_auth_headers(
        "curl http://localhost:32768/api/endpoints",
        "http://localhost:32768/api/endpoints",
        &cfg,
    );
    // No admin key or jwt, falls back to api_key for /api/ path
    assert_eq!(
        out,
        "curl -H \"X-API-Key: sk_api\" http://localhost:32768/api/endpoints"
    );
}

#[test]
fn inject_auth_skips_if_authorization_header_present() {
    let cfg = test_config(|c| c.api_key = Some("sk_api".to_string()));
    let cmd = "curl -H \"Authorization: Bearer my_token\" http://localhost:32768/v1/models";
    let out = inject_auth_headers(cmd, "http://localhost:32768/v1/models", &cfg);
    assert_eq!(out, cmd);
}

#[test]
fn inject_auth_skips_if_node_token_header_present() {
    let cfg = test_config(|c| c.api_key = Some("sk_api".to_string()));
    let cmd = "curl -H \"X-Node-Token: nt_abc\" http://localhost:32768/v1/models";
    let out = inject_auth_headers(cmd, "http://localhost:32768/v1/models", &cfg);
    assert_eq!(out, cmd);
}

#[test]
fn mask_sensitive_replaces_node_token() {
    let cmd = "curl -H \"X-Node-Token: nt_abc-123\" http://localhost:32768";
    let masked = mask_sensitive(cmd);
    // NODE_TOKEN_HEADER_RE replaces the whole header value first
    assert!(masked.contains("X-Node-Token: ***"));
    assert!(!masked.contains("nt_abc-123"));
}

#[test]
fn mask_sensitive_no_sensitive_data() {
    let cmd = "curl http://localhost:32768/v1/models";
    let masked = mask_sensitive(cmd);
    assert_eq!(masked, cmd);
}

#[test]
fn split_status_and_body_no_marker() {
    let (status, body) = split_status_and_body("just some text");
    assert!(status.is_none());
    assert_eq!(body, "just some text");
}

#[test]
fn split_status_and_body_invalid_status() {
    let (status, body) = split_status_and_body("body\n__STATUS_CODE__:abc");
    assert!(status.is_none()); // "abc" can't be parsed as u16
    assert_eq!(body, "body");
}

#[test]
fn split_status_and_body_empty_body() {
    let (status, body) = split_status_and_body("__STATUS_CODE__:404");
    assert_eq!(status, Some(404));
    assert_eq!(body, "");
}

#[test]
fn parse_curl_args_valid() {
    let args = parse_curl_args("curl -X POST http://localhost:32768").unwrap();
    assert_eq!(args, vec!["-X", "POST", "http://localhost:32768"]);
}

#[test]
fn parse_curl_args_not_curl() {
    let result = parse_curl_args("wget http://localhost");
    assert!(result.is_err());
}

#[test]
fn parse_curl_args_empty() {
    let result = parse_curl_args("");
    assert!(result.is_err());
}

#[test]
fn default_openapi_spec_structure() {
    let spec = default_openapi_spec();
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["info"]["title"].as_str().is_some());
    assert!(spec["paths"].is_object());
    assert!(spec["components"]["schemas"].is_object());
}

#[test]
fn curl_failure_error_with_error_message() {
    let result = CurlResult {
        success: false,
        status_code: Some(500),
        body: None,
        error: Some("server error".to_string()),
        duration_ms: 100,
        executed_command: "curl ...".to_string(),
    };
    let err = curl_failure_error(&result);
    assert!(err.to_string().contains("server error"));
}

#[test]
fn curl_failure_error_with_status_code() {
    let result = CurlResult {
        success: false,
        status_code: Some(404),
        body: None,
        error: None,
        duration_ms: 50,
        executed_command: "curl ...".to_string(),
    };
    let err = curl_failure_error(&result);
    assert!(err.to_string().contains("404"));
}

#[test]
fn curl_failure_error_generic() {
    let result = CurlResult {
        success: false,
        status_code: None,
        body: None,
        error: None,
        duration_ms: 10,
        executed_command: "curl ...".to_string(),
    };
    let err = curl_failure_error(&result);
    assert!(err.to_string().contains("failed"));
}

#[test]
fn openai_guide_contains_endpoints() {
    let text = openai_guide("http://localhost:32768");
    assert!(text.contains("/v1/chat/completions"));
    assert!(text.contains("/v1/models"));
    assert!(text.contains("/v1/embeddings"));
}

#[test]
fn endpoint_management_guide_contains_crud() {
    let text = endpoint_management_guide("http://localhost:32768");
    assert!(text.contains("/api/endpoints"));
    assert!(text.contains("POST"));
    assert!(text.contains("GET"));
}

#[test]
fn model_management_guide_contains_register() {
    let text = model_management_guide("http://localhost:32768");
    assert!(text.contains("/api/models/register"));
    assert!(text.contains("DELETE"));
}

#[test]
fn dashboard_guide_contains_overview() {
    let text = dashboard_guide("http://localhost:32768");
    assert!(text.contains("/api/dashboard/overview"));
    assert!(text.contains("/api/dashboard/stats"));
}

#[test]
fn sanitize_rejects_dollar_brace() {
    let err = sanitize_command("curl http://localhost:32768${HOME}").expect_err("must reject");
    assert!(err.contains("shell injection"));
}

#[test]
fn sanitize_rejects_forbidden_option_with_equals() {
    let err = sanitize_command("curl --output=/tmp/file http://localhost:32768")
        .expect_err("must reject");
    assert!(err.contains("Forbidden option"));
}

#[test]
fn sanitize_rejects_user_option() {
    let err =
        sanitize_command("curl --user admin:pass http://localhost:32768").expect_err("must reject");
    assert!(err.contains("Forbidden option"));
}

#[test]
fn extract_url_skips_compressed_flag() {
    let url = extract_url("curl --compressed http://localhost:32768/v1/models");
    assert_eq!(url.as_deref(), Some("http://localhost:32768/v1/models"));
}

// --- Issue #1070: エスケープ、閉じていない引用符、禁止オプションの別表記 ---

#[test]
fn tokenize_interprets_backslash_escapes() {
    let cases = [
        (
            r#"curl -d "{\"model\": \"m\"}" http://localhost"#,
            vec!["curl", "-d", r#"{"model": "m"}"#, "http://localhost"],
        ),
        (
            r#"curl -d '{"text": "a\nb"}'"#,
            vec!["curl", "-d", r#"{"text": "a\nb"}"#],
        ),
        (
            r#"curl -d "{\"text\": \"a\\nb\"}""#,
            vec!["curl", "-d", r#"{"text": "a\nb"}"#],
        ),
        (r"curl -H X-Name:\ a\ b", vec!["curl", "-H", "X-Name: a b"]),
        (
            "curl -s \\\n  -L \\\r\n\thttp://localhost",
            vec!["curl", "-s", "-L", "http://localhost"],
        ),
        (r#"curl -d """#, vec!["curl", "-d", ""]),
        (
            r#"curl -d '{"text": "日本語"}'"#,
            vec!["curl", "-d", r#"{"text": "日本語"}"#],
        ),
    ];
    for (command, expected) in cases {
        assert_eq!(tokenize(command).unwrap(), expected, "{command}");
    }
}

#[test]
fn sanitize_rejects_unclosed_quotes() {
    for command in [
        r#"curl -d "{\"model\": \"m\"} http://localhost:32768"#,
        "curl -d '{} http://localhost:32768",
        r"curl http://localhost:32768 \",
    ] {
        let error = sanitize_command(command).expect_err(command);
        assert!(error.contains("Unclosed quote"), "{command}: {error}");
        assert!(parse_curl_args(command).is_err(), "{command}");
    }
}

#[test]
fn sanitize_rejects_every_spelling_of_forbidden_options() {
    for option in [
        // 引用符やエスケープで分けた書き方
        r"\-o /tmp/f",
        r"-\o /tmp/f",
        r#""-"o /tmp/f"#,
        r"'-o' /tmp/f",
        r"--out\put /tmp/f",
        r#"--"output" /tmp/f"#,
        "--out\\\nput /tmp/f",
        // 値をつなげた書き方と、短いオプションをまとめた書き方
        "-o/tmp/f",
        "-so /tmp/f",
        "-sSLo/tmp/f",
        "-sO",
        "-sK /tmp/f",
        "-Lu admin:pass",
        "-sq",
        // --netrc の短い表記
        "-n",
        "-sn",
        // 古い curl が受け付ける長いオプションの省略形
        "--outpu /tmp/f",
        "--conf /tmp/f",
    ] {
        let command = format!("curl {option} http://localhost:32768/v1/models");
        let error = sanitize_command(&command).expect_err(&command);
        assert!(error.contains("Forbidden option"), "{command}: {error}");
    }
}

#[test]
fn sanitize_accepts_option_values_containing_forbidden_letters() {
    for options in [
        "-sS",
        "-XPOST",
        "-X POST",
        "-HContent-Type:application/json",
        "-sH 'Accept: application/json'",
        r#"-d"{\"model\": \"openai/gpt-oss\"}""#,
        r#"-sd '{"stream": true, "user": "u"}'"#,
        "-Anode",
        "-m10",
        "--compressed",
        "--user-agent node",
        "--output-dir-like=x",
    ] {
        let command = format!("curl {options} http://localhost:32768/v1/models");
        assert_eq!(sanitize_command(&command), Ok(()), "{command}");
    }
}

// 検査から実行までを通し、エスケープを解釈した JSON がサーバーに届くこと
#[tokio::test]
async fn execute_curl_sends_escaped_json_body() {
    use wiremock::matchers::{body_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("content-type", "application/json"))
        .and(body_json(
            json!({"model": "m", "messages": [{"content": "本文と \"引用\""}]}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
        .mount(&server)
        .await;

    let url = format!("{}/v1/chat/completions", server.uri());
    let double_quoted =
        r#""{\"model\": \"m\", \"messages\": [{\"content\": \"本文と \\\"引用\\\"\"}]}""#;
    let single_quoted = r#"'{"model": "m", "messages": [{"content": "本文と \"引用\""}]}'"#;
    for body in [double_quoted, single_quoted] {
        let args = CurlArgs {
            command: format!(r#"curl -X POST {url} -H "Content-Type: application/json" -d {body}"#),
            no_auto_auth: false,
            timeout: Some(20),
            json: true,
        };
        let result = execute_curl(&args, &test_config(|_| {})).await;
        assert!(result.is_ok(), "{body}: {result:?}");
    }
}

// --- PR #1076 のレビュー: 引数の役割（オプション、その値、URL）の判別 ---

#[test]
fn sanitize_accepts_separate_option_value_starting_with_hyphen() {
    for options in ["-A -foo", "--user-agent -foo", "-sA -o", "-d -n"] {
        let command = format!("curl {options} http://localhost:32768/v1/models");
        assert_eq!(sanitize_command(&command), Ok(()), "{command}");
    }
    for options in ["-A x -so /tmp/f", "-s -o /tmp/f", "--expand-output /tmp/f"] {
        let command = format!("curl {options} http://localhost:32768/v1/models");
        assert!(sanitize_command(&command).is_err(), "{command}");
    }
}

#[test]
fn extract_url_accepts_url_after_options_without_value() {
    let expected = "http://localhost:32768/v1/models";
    for options in ["-s", "-sSL", "-k", "--insecure", "-sX GET", "-XGET -i"] {
        let command = format!("curl {options} {expected}");
        assert_eq!(
            extract_url(&command).as_deref(),
            Some(expected),
            "{command}"
        );
    }
    let command = format!("curl -s --url {expected}");
    assert_eq!(extract_url(&command).as_deref(), Some(expected));
}

// 許可先と外部の URL を並べると、許可先向けの API キーが外部にも送られてしまう
#[tokio::test]
async fn execute_curl_does_not_contact_any_host_when_command_has_multiple_urls() {
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let allowed = format!("{}/v1/models", server.uri());
    let external = "http://external.invalid/";

    for urls in [
        format!("-s {external} {allowed}"),
        format!("{allowed} {external}"),
        format!("{allowed} --url {external}"),
        format!("{allowed} --url={external}"),
        format!("{allowed} --expand-url {external}"),
        format!("--insecure {external} {allowed}"),
        format!("--unknown-option {external} {allowed}"),
        format!("{allowed} external.invalid"),
        format!("{allowed} -: {external}"),
    ] {
        let args = CurlArgs {
            command: format!("curl {urls}"),
            no_auto_auth: false,
            timeout: Some(20),
            json: true,
        };
        let config = test_config(|c| c.api_key = Some("sk_api".to_string()));
        let error = execute_curl(&args, &config).await.expect_err(&urls);
        assert!(
            error.to_string().contains("Could not extract URL"),
            "{urls}: {error}"
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[test]
fn tokenize_joins_continued_lines_only_outside_quotes() {
    let cases = [
        ("curl \\\n\\\n  -s", vec!["curl", "-s"]),
        ("curl -s \\\n\\\r\n \\\n  -L", vec!["curl", "-s", "-L"]),
        ("curl -d 'a \\\n b'", vec!["curl", "-d", "a \\\n b"]),
        (
            "curl -d \"it's\" \\\n -H 'a: b'",
            vec!["curl", "-d", "it's", "-H", "a: b"],
        ),
        (
            "curl -A it\\'s \\\n -H 'a: b'",
            vec!["curl", "-A", "it's", "-H", "a: b"],
        ),
    ];
    for (command, expected) in cases {
        assert_eq!(tokenize(command).unwrap(), expected, "{command:?}");
    }
}

#[test]
fn inject_auth_checks_only_headers_that_are_sent() {
    let cfg = test_config(|c| c.api_key = Some("sk_api".to_string()));
    let url = "http://localhost:32768/v1/models";
    for command in [
        format!("curl {url} # X-API-Key: x"),
        format!("curl {url} -d 'Authorization: x'"),
    ] {
        let out = inject_auth_headers(&command, url, &cfg);
        assert!(out.contains("-H \"X-API-Key: sk_api\""), "{command}: {out}");
    }
    for header in [
        "-H 'x-api-key: x'",
        "-sH'X-API-Key: x'",
        "--header 'Authorization: x'",
    ] {
        let command = format!("curl {header} {url}");
        assert_eq!(inject_auth_headers(&command, url, &cfg), command);
    }
}

#[test]
fn sanitize_rejects_end_of_options_marker() {
    // 実行時に足すオプションまで URL として扱われるため、`--` は受け付けない
    let error = sanitize_command("curl -- http://localhost:32768/v1/models").unwrap_err();
    assert_eq!(error, "Forbidden option: --");
    let command = "curl -d -- http://localhost:32768/v1/models";
    assert_eq!(sanitize_command(command), Ok(()));
}

// リダイレクトやプロキシは、検査していない宛先へリクエストを届ける
#[tokio::test]
async fn execute_curl_does_not_attach_api_key_to_rerouted_request() {
    use wiremock::{matchers, Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let url = format!("{}/v1/models", server.uri());
    let config = test_config(|c| c.api_key = Some("sk_api".to_string()));
    let run = |command: String, no_auto_auth: bool| {
        let config = config.clone();
        async move {
            let args = CurlArgs {
                command,
                no_auto_auth,
                timeout: Some(20),
                json: true,
            };
            execute_curl(&args, &config).await
        }
    };

    for option in [
        "-L",
        "-sL",
        "--location",
        "--loc",
        "--location-trusted",
        "-x http://external.invalid",
        "--proxy http://external.invalid",
        "--socks5 external.invalid",
        "--connect-to ::external.invalid:80",
        "--resolve localhost:80:192.0.2.1",
    ] {
        let error = run(format!("curl {option} {url}"), false)
            .await
            .expect_err(option);
        assert!(
            error.to_string().contains("--no-auto-auth"),
            "{option}: {error}"
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());

    // 認証情報を自動で付けない場合は、従来どおり使える
    run(format!("curl -L {url}"), true).await.unwrap();
    run(format!("curl -L -H 'X-API-Key: own' {url}"), false)
        .await
        .unwrap();
}

#[test]
fn mask_sensitive_hides_keys_regardless_of_quoting() {
    for command in [
        "curl -H 'X-API''-Key: secret' http://localhost",
        "curl -H X-API-Key:\\ secret http://localhost",
        "curl -H 'x-api-key: secret' http://localhost",
        "curl -H 'X-Node-\"\"Token: x' -H X-Node\\-Token:secret http://localhost",
        "curl -H 'Authorization: Bea''rer secret' http://localhost",
    ] {
        let masked = mask_sensitive(command);
        assert!(!masked.contains("secret"), "{command}: {masked}");
        assert!(masked.contains("http://localhost"), "{masked}");
    }
    // 秘密を含まない書き方は、そのまま表示する
    let command = r#"curl -d "{\"a\": 'b'}" http://localhost"#;
    assert_eq!(mask_sensitive(command), command);
}

#[test]
fn tokenize_ignores_quotes_in_comments() {
    let expected = vec!["curl", "http://localhost", "-s", "-H", "a: b"];
    for command in [
        "curl http://localhost # don't\n  -s \\\n  -H 'a: b'",
        "curl http://localhost \\\n# don't\n  -s \\\n  -H 'a: b'",
    ] {
        assert_eq!(tokenize(command).unwrap(), expected, "{command:?}");
    }
    assert_eq!(
        tokenize("curl http://localhost/#a -d ' # b' \\# c").unwrap(),
        ["curl", "http://localhost/#a", "-d", " # b", "#", "c"]
    );
}
