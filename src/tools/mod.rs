pub mod built_in;
pub mod mcp;
pub mod security;

pub use built_in::*;
pub use mcp::*;
pub use security::*;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

impl ToolDefinition {
    pub fn new(name: &str, description: &str, input_schema: serde_json::Value) -> Self {
        Self {
            name: name.to_string(),
            description: description.to_string(),
            input_schema,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ToolCall {
    ReadFile { path: PathBuf },
    WriteFile { path: PathBuf, content: String, create: bool },
    RunShell { command: String, cwd: PathBuf, timeout_secs: Option<u64> },
}

pub struct ToolExecutor;

impl ToolExecutor {
    pub async fn execute(call: ToolCall) -> anyhow::Result<String> {
        match call {
            ToolCall::ReadFile { path } => {
                let content = tokio::fs::read_to_string(&path).await?;
                Ok(content)
            }
            ToolCall::WriteFile { path, content, create } => {
                if create {
                    tokio::fs::write(&path, content).await?;
                } else {
                    tokio::fs::write(&path, content).await?;
                }
                Ok(format!("Written to {}", path.display()))
            }
            ToolCall::RunShell { command, cwd, timeout_secs } => {
                let output = if let Some(timeout) = timeout_secs {
                    tokio::time::timeout(
                        std::time::Duration::from_secs(timeout),
                        tokio::process::Command::new("sh")
                            .arg("-c")
                            .arg(&command)
                            .current_dir(&cwd)
                            .output(),
                    )
                    .await??
                } else {
                    tokio::process::Command::new("sh")
                        .arg("-c")
                        .arg(&command)
                        .current_dir(&cwd)
                        .output()
                        .await?
                };

                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);

                if output.status.success() {
                    Ok(stdout.to_string())
                } else {
                    anyhow::bail!("Command failed: {}\n{}", stdout, stderr)
                }
            }
        }
    }
}
