pub mod state_machine;
pub mod mode;
pub mod permissions;

pub use state_machine::*;
pub use mode::*;
pub use permissions::*;

use anyhow::Result;
use std::path::PathBuf;
use tokio::sync::mpsc;
use crate::context::{ContextEngine, StaticPrefix, Summarizer};

#[derive(Debug, Clone)]
pub struct UserMessage {
    pub content: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub mode: AppMode,
}

impl UserMessage {
    pub fn new(content: String, mode: AppMode) -> Self {
        Self {
            content,
            timestamp: chrono::Utc::now(),
            mode,
        }
    }
}

#[derive(Debug, Clone)]
pub enum AgentEvent {
    UserMessage(UserMessage),
    StreamChunk(String),
    ToolResult { tool: String, success: bool, output: String },
    Error(String),
    SessionSummarized(String),
}

#[derive(Debug, Clone)]
pub enum ToolCall {
    ReadFile { path: PathBuf },
    WriteFile { path: PathBuf, content: String },
    RunShell { command: String, cwd: PathBuf, timeout_secs: Option<u64> },
}

pub struct Agent {
    state: AgentState,
    mode: AppMode,
    tx: mpsc::Sender<AgentEvent>,
    context_engine: ContextEngine,
    static_prefix: StaticPrefix,
    message_history: Vec<String>,
}

impl Agent {
    pub fn new(mode: AppMode, tx: mpsc::Sender<AgentEvent>) -> Self {
        let static_prefix = StaticPrefix::new("You are OpenWith Harness, an AI coding assistant.")
            .with_tools("Available tools: read_file, write_file, run_shell")
            .with_constraints("Always confirm destructive actions. Stay within project directory.");

        Self {
            state: AgentState::Idle,
            mode,
            tx,
            context_engine: ContextEngine::default(),
            static_prefix,
            message_history: Vec::new(),
        }
    }

    pub fn with_state(mut self, state: AgentState) -> Self {
        self.state = state;
        self
    }

    pub async fn run_loop(&mut self, mut rx: mpsc::Receiver<UserMessage>) -> Result<()> {
        tracing::info!("Agent loop started, mode: {:?}", self.mode);

        while let Some(msg) = rx.recv().await {
            self.state = AgentState::Thinking;
            self.context_engine.increment_turn();

            // Track token usage
            let input_tokens = msg.content.len() / 4;
            self.context_engine.add_tokens(input_tokens);
            self.message_history.push(msg.content.clone());

            // Check summarization needs
            if self.context_engine.should_force_summarize() {
                self.trigger_summarization().await;
            }

            // Build context-aware prompt
            let context_prompt = self.build_context_prompt(&msg.content);

            let response = crate::api::client::ApiClient::default()
                .chat_with_context(&context_prompt, &self.mode)
                .await;

            match response {
                Ok(resp) => {
                    self.state = AgentState::Output;
                    let response_tokens = resp.len() / 4;
                    self.context_engine.add_tokens(response_tokens);
                    self.message_history.push(resp.clone());
                    let _ = self.tx.send(AgentEvent::StreamChunk(resp)).await;
                }
                Err(e) => {
                    self.state = AgentState::Error;
                    let _ = self.tx.send(AgentEvent::Error(e.to_string())).await;
                }
            }

            self.state = AgentState::Idle;
        }

        Ok(())
    }

    fn build_context_prompt(&self, user_input: &str) -> String {
        let mut parts = Vec::new();

        // System prompt from static prefix
        if !self.static_prefix.system_prompt.is_empty() {
            parts.push(self.static_prefix.system_prompt.clone());
        }

        // Tools and constraints
        if !self.static_prefix.tools_section.is_empty() {
            parts.push(self.static_prefix.tools_section.clone());
        }
        if !self.static_prefix.constraints_section.is_empty() {
            parts.push(self.static_prefix.constraints_section.clone());
        }

        // Session info
        let turns = self.context_engine.session_turns();
        let tokens = self.context_engine.current_tokens();
        if turns > 3 {
            parts.push(format!(
                "[Session: {} turns, ~{} tokens. Recent: {}]",
                turns,
                tokens,
                self.message_history.iter().rev().take(4).cloned().collect::<Vec<_>>().join(" | ")
            ));
        }

        // Current user input
        parts.push(format!("User: {}", user_input));

        parts.join("\n")
    }

    async fn trigger_summarization(&mut self) {
        tracing::info!("Triggering session summarization");

        let summary = Summarizer::summarize(&self.message_history, self.context_engine.max_tokens);
        let summary_text = format!(
            "[Session summarized: {} turns reduced to ~{} tokens. Summary: {}]",
            self.message_history.len(),
            summary.token_count,
            summary.summary
        );

        // Keep only recent messages
        let keep_count = 2.min(self.message_history.len());
        self.message_history = self.message_history.clone().into_iter().rev().take(keep_count).rev().collect();

        self.context_engine.apply_summary(&summary);

        let _ = self.tx.send(AgentEvent::SessionSummarized(summary_text.clone())).await;
        tracing::info!("Session summarized: {}", summary_text);
    }

    pub fn get_state(&self) -> AgentState {
        self.state
    }

    pub fn set_mode(&mut self, mode: AppMode) {
        self.mode = mode;
    }

    pub fn context_stats(&self) -> (usize, usize) {
        (self.context_engine.session_turns(), self.context_engine.current_tokens())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_agent_creation() {
        let (tx, _rx) = mpsc::channel(32);
        let agent = Agent::new(AppMode::Agent, tx);
        assert_eq!(agent.state, AgentState::Idle);
    }
}
