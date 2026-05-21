//! HTTP API Server - Daemon mode with full REST routes

use anyhow::Result;
use axum::{
    extract::State,
    http::{StatusCode, header},
    response::{Html, Json, IntoResponse},
    routing::{get, post, put},
    Router,
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::cors::{Any, CorsLayer};

use crate::config::{AppConfig, ChatMessage, SystemStatus, Tool, ToolResult};

/// Shared application state
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<parking_lot::RwLock<AppConfig>>,
    pub session_turns: Arc<std::sync::atomic::AtomicUsize>,
    pub token_usage: Arc<std::sync::atomic::AtomicUsize>,
}

impl AppState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config: Arc::new(parking_lot::RwLock::new(config)),
            session_turns: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            token_usage: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }
    }
}

/// API Response wrapper
#[derive(Serialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn err(error: impl Into<String>) -> Self {
        Self {
            success: false,
            data: None,
            error: Some(error.into()),
        }
    }
}

/// Chat request from client
#[derive(Debug, Deserialize)]
pub struct ChatRequest {
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<usize>,
    pub stream: Option<bool>,
}

/// Tool execution request
#[derive(Debug, Deserialize)]
pub struct ToolCallRequest {
    pub tool: String,
    pub args: serde_json::Value,
}

/// Config update request
#[derive(Debug, Deserialize)]
pub struct ConfigUpdateRequest {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub api_key: Option<String>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<usize>,
}

/// CORS config
fn cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any)
}

/// GET / - Health check
async fn health() -> Json<ApiResponse<&'static str>> {
    Json(ApiResponse::ok("Harness API is running"))
}

/// GET /ui - HTML configuration page
async fn ui_config(State(state): State<AppState>) -> Html<String> {
    let config = state.config.read().clone();
    let provider_name = config.provider.to_string();
    let model = config.provider_config.model.clone();
    let temperature = config.provider_config.temperature;
    let max_tokens = config.provider_config.max_tokens;
    let api_key_display = config.provider_config.api_key
        .as_ref()
        .map(|k| if k.is_empty() { "Not set".to_string() } else { "****".to_string() + &k.chars().last().map(|c| c.to_string()).unwrap_or_default() })
        .unwrap_or_else(|| "Not set (use env var)".to_string());

    let providers = vec!["DeepSeek", "Anthropic", "OpenAI", "OpenAICompatible", "Ollama"];
    let providers_json = r#"["DeepSeek","Anthropic","OpenAI","OpenAICompatible","Ollama"]"#;

    let html = format!(r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>OpenWith Harness - Configuration</title>
    <style>
        * {{ margin: 0; padding: 0; box-sizing: border-box; }}
        body {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; background: #f5f5f5; color: #333; min-height: 100vh; display: flex; justify-content: center; align-items: center; padding: 20px; }}
        .container {{ background: #fff; border-radius: 12px; padding: 32px; width: 100%; max-width: 600px; box-shadow: 0 4px 20px rgba(0,0,0,0.1); }}
        h1 {{ color: #0066cc; margin-bottom: 24px; font-size: 24px; }}
        .section {{ margin-bottom: 20px; }}
        label {{ display: block; color: #666; font-size: 13px; margin-bottom: 6px; font-weight: 500; }}
        select, input {{ width: 100%; padding: 12px; border-radius: 8px; border: 1px solid #ddd; background: #fff; color: #333; font-size: 14px; outline: none; transition: border-color 0.2s; }}
        select:focus, input:focus {{ border-color: #0066cc; }}
        .row {{ display: flex; gap: 16px; }}
        .col {{ flex: 1; }}
        .btn {{ background: #0066cc; color: #fff; border: none; padding: 14px 24px; border-radius: 8px; font-weight: 600; cursor: pointer; font-size: 14px; width: 100%; transition: background 0.2s; }}
        .btn:hover {{ background: #0052a3; }}
        .btn:disabled {{ background: #ccc; cursor: not-allowed; }}
        .status {{ margin-top: 16px; padding: 12px; border-radius: 8px; text-align: center; font-size: 14px; display: none; }}
        .status.success {{ background: #d4edda; color: #155724; display: block; border: 1px solid #c3e6cb; }}
        .status.error {{ background: #f8d7da; color: #721c24; display: block; border: 1px solid #f5c6cb; }}
        .api-key-note {{ font-size: 12px; color: #999; margin-top: 4px; }}
        .hint {{ font-size: 12px; color: #888; margin-top: 4px; }}
    </style>
</head>
<body>
    <div class="container">
        <h1>⚙️ OpenWith Harness 配置</h1>

        <div class="section">
            <label>API Provider</label>
            <select id="provider">
                {providers_html}
            </select>
        </div>

        <div class="row">
            <div class="col">
                <div class="section">
                    <label>Model</label>
                    <input type="text" id="model" value="{model}">
                </div>
            </div>
            <div class="col">
                <div class="section">
                    <label>Temperature</label>
                    <input type="number" id="temperature" step="0.1" min="0" max="2" value="{temperature}">
                </div>
            </div>
        </div>

        <div class="row">
            <div class="col">
                <div class="section">
                    <label>Max Tokens</label>
                    <input type="number" id="max_tokens" min="1" max="100000" value="{max_tokens}">
                </div>
            </div>
            <div class="col">
                <div class="section">
                    <label>API Key</label>
                    <input type="password" id="api_key" placeholder="Use env var or set here">
                    <div class="api-key-note">Current: {api_key_display}</div>
                </div>
            </div>
        </div>

        <button class="btn" id="saveBtn" onclick="saveConfig()">💾 保存配置</button>

        <div class="status" id="status"></div>
    </div>

    <script>
        const providers = {providers_json};

        async function saveConfig() {{
            const btn = document.getElementById('saveBtn');
            const status = document.getElementById('status');

            const data = {{
                provider: document.getElementById('provider').value,
                model: document.getElementById('model').value,
                temperature: parseFloat(document.getElementById('temperature').value),
                max_tokens: parseInt(document.getElementById('max_tokens').value),
                api_key: document.getElementById('api_key').value || null
            }};

            btn.disabled = true;
            btn.textContent = 'Saving...';

            try {{
                const res = await fetch('/config', {{
                    method: 'PUT',
                    headers: {{ 'Content-Type': 'application/json' }},
                    body: JSON.stringify(data)
                }});
                const json = await res.json();

                if (json.success) {{
                    status.className = 'status success';
                    status.textContent = '✓ 配置已保存！';
                }} else {{
                    status.className = 'status error';
                    status.textContent = '✗ ' + json.error;
                }}
            }} catch (e) {{
                status.className = 'status error';
                status.textContent = '✗ 请求失败: ' + e.message;
            }}

            btn.disabled = false;
            btn.textContent = '💾 保存配置';
            setTimeout(() => {{ status.style.display = 'none'; }}, 3000);
        }}

        // Set current provider in dropdown
        document.getElementById('provider').value = '{provider_name}';
    </script>
</body>
</html>"#,
        providers_html = providers.iter().map(|p| format!("<option value=\"{}\">{}</option>", p, p)).collect::<String>(),
        providers_json = providers_json,
        provider_name = provider_name,
        model = model,
        temperature = temperature,
        max_tokens = max_tokens,
        api_key_display = api_key_display
    );

    Html(html)
}

/// GET /status - System status
async fn get_status(State(state): State<AppState>) -> Json<ApiResponse<SystemStatus>> {
    let config = state.config.read();
    let status = SystemStatus {
        version: env!("CARGO_PKG_VERSION").to_string(),
        provider: config.provider.to_string(),
        model: config.model(),
        connected: config.api_key().is_some(),
        session_turns: state.session_turns.load(std::sync::atomic::Ordering::Relaxed),
        token_usage: state.token_usage.load(std::sync::atomic::Ordering::Relaxed),
        features: config.features.clone(),
    };
    Json(ApiResponse::ok(status))
}

/// GET /config - Get configuration
async fn get_config(State(state): State<AppState>) -> Json<ApiResponse<AppConfig>> {
    let config = state.config.read().clone();
    Json(ApiResponse::ok(config))
}

/// PUT /config - Update configuration
async fn update_config(
    State(state): State<AppState>,
    Json(req): Json<ConfigUpdateRequest>,
) -> Json<ApiResponse<String>> {
    let mut config = state.config.write().clone();

    if let Some(provider) = req.provider {
        if let Ok(p) = provider.parse() {
            config.provider = p;
            config.provider_config.model = p.default_model().to_string();
        }
    }
    if let Some(model) = req.model {
        config.provider_config.model = model;
    }
    if let Some(api_key) = req.api_key {
        config.provider_config.api_key = Some(api_key);
    }
    if let Some(temp) = req.temperature {
        config.provider_config.temperature = temp;
    }
    if let Some(max_tok) = req.max_tokens {
        config.provider_config.max_tokens = max_tok;
    }

    // Save to file
    if let Err(e) = config.save_default() {
        return Json(ApiResponse::err(format!("Failed to save config: {}", e)));
    }

    // Update state
    *state.config.write() = config;

    Json(ApiResponse::ok("Configuration updated".to_string()))
}

/// POST /chat - Send chat message
async fn chat(
    State(state): State<AppState>,
    Json(req): Json<ChatRequest>,
) -> Json<ApiResponse<crate::config::ChatResponse>> {
    state.session_turns.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    // Build messages for API
    let messages: Vec<crate::config::ChatMessage> = req.messages;

    // Estimate tokens
    let estimated_tokens: usize = messages
        .iter()
        .map(|m| m.content.len() / 4)
        .sum();
    state.token_usage.fetch_add(estimated_tokens, std::sync::atomic::Ordering::Relaxed);

    // Get API key
    let (api_key, endpoint, model) = {
        let config = state.config.read();
        let key = config.api_key();
        let ep = config.api_endpoint();
        let m = config.model();
        (key, ep, m)
    };

    let api_key = match api_key {
        Some(key) => key,
        None => {
            return Json(ApiResponse::err("No API key configured. Set HARNESS_API_KEY or configure via /config"));
        }
    };

    // Call the actual API
    let result = call_chat_api(
        endpoint,
        &api_key,
        &model,
        messages,
        req.temperature.unwrap_or(0.7),
        req.max_tokens.unwrap_or(4096),
    )
    .await;

    match result {
        Ok(response) => Json(ApiResponse::ok(response)),
        Err(e) => Json(ApiResponse::err(format!("API call failed: {}", e))),
    }
}

/// GET /tools - List available tools
async fn list_tools() -> Json<ApiResponse<Vec<Tool>>> {
    let tools = vec![
        Tool {
            name: "read_file".to_string(),
            description: "Read contents of a file".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"}
                },
                "required": ["path"]
            }),
        },
        Tool {
            name: "write_file".to_string(),
            description: "Write content to a file".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "content": {"type": "string"}
                },
                "required": ["path", "content"]
            }),
        },
        Tool {
            name: "run_shell".to_string(),
            description: "Execute a shell command".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string"},
                    "cwd": {"type": "string"},
                    "timeout_secs": {"type": "number"}
                },
                "required": ["command"]
            }),
        },
    ];
    Json(ApiResponse::ok(tools))
}

/// POST /tools/execute - Execute a tool
async fn execute_tool(
    State(state): State<AppState>,
    Json(req): Json<ToolCallRequest>,
) -> Json<ApiResponse<ToolResult>> {
    let start = std::time::Instant::now();

    let result = match req.tool.as_str() {
        "read_file" => {
            if let Some(path) = req.args.get("path").and_then(|p| p.as_str()) {
                match tokio::fs::read_to_string(path).await {
                    Ok(content) => ToolResult {
                        success: true,
                        output: Some(content),
                        error: None,
                        duration_ms: start.elapsed().as_millis() as u64,
                    },
                    Err(e) => ToolResult {
                        success: false,
                        output: None,
                        error: Some(e.to_string()),
                        duration_ms: start.elapsed().as_millis() as u64,
                    },
                }
            } else {
                ToolResult {
                    success: false,
                    output: None,
                    error: Some("Missing 'path' argument".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }
            }
        }
        "write_file" => {
            let path = req.args.get("path").and_then(|p| p.as_str());
            let content = req.args.get("content").and_then(|c| c.as_str());
            match (path, content) {
                (Some(p), Some(c)) => match tokio::fs::write(p, c).await {
                    Ok(_) => ToolResult {
                        success: true,
                        output: Some(format!("Written to {}", p)),
                        error: None,
                        duration_ms: start.elapsed().as_millis() as u64,
                    },
                    Err(e) => ToolResult {
                        success: false,
                        output: None,
                        error: Some(e.to_string()),
                        duration_ms: start.elapsed().as_millis() as u64,
                    },
                },
                _ => ToolResult {
                    success: false,
                    output: None,
                    error: Some("Missing 'path' or 'content' argument".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                },
            }
        }
        "run_shell" => {
            let command = req.args.get("command").and_then(|c| c.as_str()).unwrap_or("");
            let cwd = req.args.get("cwd").and_then(|c| c.as_str()).unwrap_or(".");
            let timeout = req.args.get("timeout_secs").and_then(|t| t.as_u64()).unwrap_or(60);

            let output = tokio::process::Command::new("sh")
                .arg("-c")
                .arg(command)
                .current_dir(cwd)
                .output();

            match tokio::time::timeout(std::time::Duration::from_secs(timeout), output).await {
                Ok(Ok(out)) => {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    if out.status.success() {
                        ToolResult {
                            success: true,
                            output: Some(stdout.to_string()),
                            error: None,
                            duration_ms: start.elapsed().as_millis() as u64,
                        }
                    } else {
                        ToolResult {
                            success: false,
                            output: Some(stdout.to_string()),
                            error: Some(stderr.to_string()),
                            duration_ms: start.elapsed().as_millis() as u64,
                        }
                    }
                }
                Ok(Err(e)) => ToolResult {
                    success: false,
                    output: None,
                    error: Some(e.to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                },
                Err(_) => ToolResult {
                    success: false,
                    output: None,
                    error: Some("Command timed out".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                },
            }
        }
        _ => ToolResult {
            success: false,
            output: None,
            error: Some(format!("Unknown tool: {}", req.tool)),
            duration_ms: start.elapsed().as_millis() as u64,
        },
    };

    Json(ApiResponse::ok(result))
}

/// Call the actual chat API
async fn call_chat_api(
    endpoint: String,
    api_key: &str,
    model: &str,
    messages: Vec<crate::config::ChatMessage>,
    temperature: f32,
    max_tokens: usize,
) -> Result<crate::config::ChatResponse> {
    use reqwest::Client;

    let client = Client::new();

    // Build request payload
    let payload = serde_json::json!({
        "model": model,
        "messages": messages.iter().map(|m| {
            serde_json::json!({
                "role": m.role,
                "content": m.content
            })
        }).collect::<Vec<_>>(),
        "temperature": temperature,
        "max_tokens": max_tokens,
    });

    // Determine if this is Anthropic
    let is_anthropic = endpoint.contains("anthropic");

    let request = if is_anthropic {
        // Anthropic uses messages endpoint
        let anthropic_payload = serde_json::json!({
            "model": model,
            "messages": messages.iter().map(|m| {
                serde_json::json!({
                    "role": m.role,
                    "content": m.content
                })
            }).collect::<Vec<_>>(),
            "max_tokens": max_tokens,
        });

        client.post(format!("{}/messages", endpoint))
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .body(serde_json::to_string(&anthropic_payload)?)
    } else {
        // OpenAI compatible
        client.post(format!("{}/chat/completions", endpoint))
            .header("Authorization", format!("Bearer {}", api_key))
            .header("content-type", "application/json")
            .body(serde_json::to_string(&payload)?)
    };

    let response = request.send().await?;
    let json: serde_json::Value = response.json().await?;

    // Parse response based on provider
    if is_anthropic {
        // Anthropic response format
        let content = json["content"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|obj| obj.get("text"))
            .and_then(|t| t.as_str())
            .unwrap_or("");

        Ok(crate::config::ChatResponse {
            id: json["id"].as_str().unwrap_or("").to_string(),
            model: model.to_string(),
            choices: vec![crate::config::ChatChoice {
                message: crate::config::ChatMessage {
                    role: "assistant".to_string(),
                    content: content.to_string(),
                },
                finish_reason: json["stop_reason"].as_str().unwrap_or("end").to_string(),
            }],
            usage: Some(crate::config::TokenUsage {
                prompt_tokens: json["usage"]["input_tokens"].as_u64().unwrap_or(0) as u32,
                completion_tokens: json["usage"]["output_tokens"].as_u64().unwrap_or(0) as u32,
                total_tokens: json["usage"]["input_tokens"].as_u64().unwrap_or(0) as u32
                    + json["usage"]["output_tokens"].as_u64().unwrap_or(0) as u32,
            }),
        })
    } else {
        // OpenAI compatible response format
        let content = json["choices"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|choice| choice.get("message"))
            .and_then(|msg| msg.get("content"))
            .and_then(|c| c.as_str())
            .unwrap_or("");

        Ok(crate::config::ChatResponse {
            id: json["id"].as_str().unwrap_or("").to_string(),
            model: json["model"].as_str().unwrap_or(model).to_string(),
            choices: vec![crate::config::ChatChoice {
                message: crate::config::ChatMessage {
                    role: "assistant".to_string(),
                    content: content.to_string(),
                },
                finish_reason: json["choices"]
                    .as_array()
                    .and_then(|arr| arr.first())
                    .and_then(|c| c.get("finish_reason"))
                    .and_then(|f| f.as_str())
                    .unwrap_or("stop")
                    .to_string(),
            }],
            usage: Some(crate::config::TokenUsage {
                prompt_tokens: json["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32,
                completion_tokens: json["usage"]["completion_tokens"].as_u64().unwrap_or(0) as u32,
                total_tokens: json["usage"]["total_tokens"].as_u64().unwrap_or(0) as u32,
            }),
        })
    }
}

/// Start the HTTP server
pub async fn start(port: u16, config: AppConfig) -> Result<()> {
    let state = AppState::new(config);

    let app = Router::new()
        .route("/", get(health))
        .route("/ui", get(ui_config))
        .route("/status", get(get_status))
        .route("/config", get(get_config))
        .route("/config", put(update_config))
        .route("/chat", post(chat))
        .route("/tools", get(list_tools))
        .route("/tools/execute", post(execute_tool))
        .layer(cors())
        .with_state(state);

    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let listener = TcpListener::bind(addr).await?;

    tracing::info!("Harness API server listening on http://{}", addr);
    tracing::info!("Available routes:");
    tracing::info!("  GET  /           - Health check");
    tracing::info!("  GET  /ui         - HTML configuration page");
    tracing::info!("  GET  /status     - System status");
    tracing::info!("  GET  /config     - Get configuration");
    tracing::info!("  PUT  /config     - Update configuration");
    tracing::info!("  POST /chat       - Send chat message");
    tracing::info!("  GET  /tools      - List available tools");
    tracing::info!("  POST /tools/execute - Execute a tool");

    axum::serve(listener, app).await?;

    Ok(())
}