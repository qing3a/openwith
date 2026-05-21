//! MCP (Model Context Protocol) Client - Phase 5
//! Implements JSON-RPC over stdio communication with MCP servers

use anyhow::{anyhow, Result};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// MCP protocol types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcResponse {
    Success {
        id: u64,
        result: serde_json::Value,
    },
    Error {
        id: u64,
        error: JsonRpcError,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl JsonRpcRequest {
    pub fn new(method: &str, params: Option<serde_json::Value>) -> Self {
        static mut REQUEST_ID: u64 = 0;
        // SAFETY: single-threaded tokio context
        unsafe {
            REQUEST_ID += 1;
            Self {
                jsonrpc: "2.0".to_string(),
                id: REQUEST_ID,
                method: method.to_string(),
                params,
            }
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// MCP server connection
pub struct McpServer {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    child: Option<Child>,
    request_id: Arc<RwLock<u64>>,
    stdin: Option<Box<dyn Write + Send>>,
    stdout: Option<Box<dyn BufRead + Send>>,
}

impl McpServer {
    pub fn new(name: &str, command: &str) -> Self {
        Self {
            name: name.to_string(),
            command: command.to_string(),
            args: Vec::new(),
            env: HashMap::new(),
            child: None,
            request_id: Arc::new(RwLock::new(0)),
            stdin: None,
            stdout: None,
        }
    }

    pub fn with_args(mut self, args: Vec<String>) -> Self {
        self.args = args;
        self
    }

    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.insert(key.to_string(), value.to_string());
        self
    }

    /// Start the MCP server process
    pub fn start(&mut self) -> Result<()> {
        let mut cmd = Command::new(&self.command);
        cmd.args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        for (key, value) in &self.env {
            cmd.env(key, value);
        }

        let mut child = cmd.spawn()?;

        let stdin = child.stdin.take().ok_or_else(|| anyhow!("Failed to take stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("Failed to take stdout"))?;

        self.child = Some(child);
        self.stdin = Some(Box::new(stdin));
        self.stdout = Some(Box::new(BufReader::new(stdout)));

        tracing::info!("MCP server '{}' started", self.name);
        Ok(())
    }

    /// Send a JSON-RPC request and wait for response
    pub fn send_request(&mut self, method: &str, params: Option<serde_json::Value>) -> Result<serde_json::Value> {
        let id = {
            let mut id_guard = self.request_id.write();
            *id_guard += 1;
            *id_guard
        };

        let request = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id,
            method: method.to_string(),
            params,
        };

        let json = request.to_json();
        let line = format!("Content-Length: {}\n\n{}", json.len(), json);

        let stdin = self.stdin.as_mut().ok_or_else(|| anyhow!("Stdin not available"))?;
        stdin.write_all(line.as_bytes())?;
        stdin.flush()?;

        // Read response
        let stdout = self.stdout.as_mut().ok_or_else(|| anyhow!("Stdout not available"))?;
        let mut header_line = String::new();
        let mut content_length = 0;

        loop {
            header_line.clear();
            let bytes = stdout.read_line(&mut header_line)?;
            if bytes == 0 {
                return Err(anyhow!("Connection closed"));
            }

            let line = header_line.trim();
            if line.is_empty() {
                break;
            }

            if line.starts_with("Content-Length: ") {
                content_length = line["Content-Length: ".len()..].trim().parse().unwrap_or(0);
            }
        }

        let mut buffer = vec![0u8; content_length];
        stdout.read_exact(&mut buffer)?;

        let response_str = String::from_utf8(buffer)?;
        let response: JsonRpcResponse = serde_json::from_str(&response_str)?;

        match response {
            JsonRpcResponse::Success { id: _, result } => Ok(result),
            JsonRpcResponse::Error { id: _, error } => Err(anyhow!("RPC Error {}: {}", error.code, error.message)),
        }
    }

    /// Stop the MCP server
    pub fn stop(&mut self) -> Result<()> {
        if let Some(mut child) = self.child.take() {
            child.kill()?;
            child.wait()?;
            tracing::info!("MCP server '{}' stopped", self.name);
        }
        self.stdin = None;
        self.stdout = None;
        Ok(())
    }
}

/// MCP tool definition from server
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// MCP client managing multiple server connections
#[derive(Clone)]
pub struct McpClient {
    servers: Arc<RwLock<HashMap<String, McpServer>>>,
    tools: Arc<RwLock<HashMap<String, Vec<McpTool>>>>,
}

impl Default for McpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl McpClient {
    pub fn new() -> Self {
        Self {
            servers: Arc::new(RwLock::new(HashMap::new())),
            tools: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Register an MCP server from configuration
    pub fn register_server(&self, config: &McpServerConfig) -> Result<()> {
        let mut server = McpServer::new(&config.name, &config.command)
            .with_args(config.args.clone());

        for (key, value) in &config.env {
            server = server.with_env(key, value);
        }

        server.start()?;

        // Initialize server tools
        let tools = server.send_request("tools/list", None)?;
        let tools: Vec<McpTool> = serde_json::from_value(tools)
            .unwrap_or_else(|_| Vec::new());

        self.servers.write().insert(config.name.clone(), server);
        self.tools.write().insert(config.name.clone(), tools.clone());

        tracing::info!("Registered MCP server '{}' with {} tools", config.name, tools.len());
        Ok(())
    }

    /// List all available tools from all servers
    pub fn list_tools(&self) -> Vec<(String, McpTool)> {
        self.tools
            .read()
            .iter()
            .flat_map(|(server_name, tools)| {
                tools.iter().map(|t| (server_name.clone(), t.clone())).collect::<Vec<_>>()
            })
            .collect()
    }

    /// Execute a tool on a specific server
    pub async fn execute_tool(
        &self,
        server_name: &str,
        tool_name: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let mut servers = self.servers.write();

        let server = servers
            .get_mut(server_name)
            .ok_or_else(|| anyhow!("Server '{}' not found", server_name))?;

        let result = server.send_request(
            "tools/call",
            Some(serde_json::json!({
                "name": tool_name,
                "arguments": arguments
            })),
        )?;

        Ok(result)
    }

    /// Unregister a server
    pub fn unregister_server(&self, name: &str) -> bool {
        let mut servers = self.servers.write();
        let mut tools = self.tools.write();

        if let Some(mut server) = servers.remove(name) {
            let _ = server.stop();
        }
        tools.remove(name);
        tracing::info!("Unregistered MCP server '{}'", name);
        true
    }

    /// Get server status
    pub fn server_status(&self) -> Vec<(String, bool)> {
        self.servers
            .read()
            .iter()
            .map(|(name, _)| (name.clone(), true))
            .collect()
    }
}

/// MCP server configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub enabled: bool,
}

impl McpServerConfig {
    pub fn from_file(path: &Path) -> Result<Vec<Self>> {
        let content = std::fs::read_to_string(path)?;
        let configs: Vec<Self> = if path.extension().map(|e| e == "toml").unwrap_or(false) {
            toml::from_str(&content)?
        } else {
            serde_json::from_str(&content)?
        };
        Ok(configs)
    }

    pub fn from_env() -> Vec<Self> {
        let mut configs = Vec::new();

        // Check for MCP server configs in environment
        if let Ok(servers_str) = std::env::var("HARNESS_MCP_SERVERS") {
            if let Ok(parsed) = serde_json::from_str::<Vec<McpServerConfig>>(&servers_str) {
                configs.extend(parsed);
            }
        }

        configs
    }
}

/// Async MCP client with event-based communication
pub struct AsyncMcpClient {
    client: McpClient,
    event_tx: mpsc::Sender<McpEvent>,
}

#[derive(Debug, Clone)]
pub enum McpEvent {
    ToolResult { server: String, tool: String, result: serde_json::Value },
    Error { server: String, error: String },
    ServerStarted { server: String },
    ServerStopped { server: String },
}

impl AsyncMcpClient {
    pub fn new() -> Self {
        Self {
            client: McpClient::new(),
            event_tx: mpsc::channel(32).0,
        }
    }

    pub fn with_event_channel(tx: mpsc::Sender<McpEvent>) -> Self {
        Self {
            client: McpClient::new(),
            event_tx: tx,
        }
    }

    /// Load servers from configuration file
    pub async fn load_servers(&self, config_path: &Path) -> Result<()> {
        let configs = McpServerConfig::from_file(config_path)?;

        for config in configs {
            if config.enabled {
                if let Err(e) = self.client.register_server(&config) {
                    tracing::warn!("Failed to load MCP server '{}': {}", config.name, e);
                }
            }
        }

        Ok(())
    }

    /// Execute tool with timeout
    pub async fn execute_with_timeout(
        &self,
        server: &str,
        tool: &str,
        args: serde_json::Value,
        timeout: Duration,
    ) -> Result<serde_json::Value> {
        let client = self.client.clone();
        let server = server.to_string();
        let tool = tool.to_string();

        let result = tokio::time::timeout(timeout, async move {
            client.execute_tool(&server, &tool, args).await
        })
        .await??;

        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_json_rpc_request() {
        let request = JsonRpcRequest::new(
            "tools/list",
            Some(serde_json::json!({})),
        );

        let json = request.to_json();
        assert!(json.contains("\"method\":\"tools/list\""));
        assert!(json.contains("\"jsonrpc\":\"2.0\""));
    }

    #[test]
    fn test_mcp_server_config_from_env() {
        std::env::set_var("HARNESS_MCP_SERVERS", "[]");
        let configs = McpServerConfig::from_env();
        assert!(configs.is_empty());
    }

    #[test]
    fn test_mcp_client_creation() {
        let client = McpClient::new();
        assert!(client.list_tools().is_empty());
    }

    #[test]
    fn test_server_status() {
        let client = McpClient::new();
        let status = client.server_status();
        assert!(status.is_empty());
    }
}