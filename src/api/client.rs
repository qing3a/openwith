use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::agent::mode::AppMode;

#[derive(Debug, Clone)]
pub struct ApiClient {
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl Default for ApiClient {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Message {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub stream: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatResponseChoice {
    pub message: Message,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatResponse {
    pub choices: Vec<ChatResponseChoice>,
}

impl ApiClient {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            client,
            base_url: std::env::var("HARNESS_API_URL")
                .unwrap_or_else(|_| "https://api.anthropic.com".to_string()),
            api_key: std::env::var("HARNESS_API_KEY")
                .or_else(|_| std::env::var("ANTHROPIC_API_KEY"))
                .ok(),
        }
    }

    pub async fn chat(&self, content: &str, _mode: &AppMode) -> Result<String> {
        // 优先使用环境变量中的 API key 进行真实调用
        if let Some(ref api_key) = self.api_key {
            return self.real_chat(content, api_key).await;
        }

        // 否则回退到模拟响应（无 API key 时）
        self.simulate_chat(content).await
    }

    pub async fn chat_with_context(&self, context_prompt: &str, _mode: &AppMode) -> Result<String> {
        // 优先使用环境变量中的 API key 进行真实调用
        if let Some(ref api_key) = self.api_key {
            return self.real_chat(context_prompt, api_key).await;
        }

        // 否则回退到模拟响应（无 API key 时）
        self.simulate_chat(context_prompt).await
    }

    async fn real_chat(&self, content: &str, api_key: &str) -> Result<String> {
        let messages = vec![Message {
            role: "user".to_string(),
            content: content.to_string(),
        }];

        let request = ChatRequest {
            model: std::env::var("HARNESS_MODEL")
                .unwrap_or_else(|_| "claude-sonnet-4-20250514".to_string()),
            messages,
            stream: false,
        };

        let body = serde_json::to_string(&request)?;

        let resp = self
            .client
            .post(format!("{}/v1/messages", self.base_url))
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await?;

        let json: serde_json::Value = resp.json().await?;

        let text = json["content"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|obj| obj.get("text"))
            .and_then(|t| t.as_str())
            .unwrap_or("Failed to parse response")
            .to_string();

        Ok(text)
    }

    async fn simulate_chat(&self, content: &str) -> Result<String> {
        let user_msg = content.to_lowercase();

        let response = if user_msg.contains("你好") || user_msg.contains("hi") || user_msg.contains("hello") {
            "你好！我是 OpenWith Harness，一个 AI 原生开发环境。你可以问我关于代码的问题，或者让我帮你完成任务。当前运行在模拟模式（无 API key），请设置 HARNESS_API_KEY 环境变量以启用真实 AI 对话。".to_string()
        } else if user_msg.contains("模式") || user_msg.contains("mode") {
            "当前支持三种模式：\n- **agent**: 正常执行，可使用工具\n- **plan**: 仅规划，不执行危险操作\n- **yolo**: 完全信任，跳过所有确认\n\n可通过 /mode <mode> 命令切换。".to_string()
        } else if user_msg.contains("工具") || user_msg.contains("tool") {
            "可用内置工具：\n- **read_file**: 读取文件内容\n- **write_file**: 写入文件\n- **run_shell**: 执行 shell 命令\n\n所有工具调用都会被记录和安全检查。".to_string()
        } else if user_msg.contains("帮助") || user_msg.contains("help") {
            "Harness AI 助手使用指南：\n\n**基本命令**\n- /mode <plan|agent|yolo> - 切换模式\n- /tools - 查看可用工具\n- /clear - 清空对话历史\n- /quit 或 q - 退出\n\n**快捷键**\n- Enter - 发送消息\n- Ctrl+C - 取消当前操作\n- ↑/↓ - 浏览历史".to_string()
        } else {
            format!(
                "收到你的消息：\"{}\"\n\n[模拟模式] 当前没有配置 API key，请设置 HARNESS_API_KEY 环境变量。\n你也可以问我关于模式、工具或帮助的问题。",
                content
            )
        };

        Ok(response)
    }
}

impl Message {
    pub fn user(content: &str) -> Self {
        Self {
            role: "user".to_string(),
            content: content.to_string(),
        }
    }

    pub fn assistant(content: &str) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.to_string(),
        }
    }
}
