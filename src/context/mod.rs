pub mod prefix;
pub mod constraints;
pub mod summarizer;
pub mod budget;

pub use prefix::*;
pub use constraints::*;
pub use summarizer::*;
pub use budget::*;

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use parking_lot::RwLock;

#[derive(Debug, Clone)]
pub struct ContextEngine {
    pub max_tokens: usize,
    current_tokens: Arc<RwLock<usize>>,
    summarization_threshold: f64,
    session_turns: Arc<RwLock<usize>>,
}

impl Default for ContextEngine {
    fn default() -> Self {
        Self {
            max_tokens: 32_768,
            current_tokens: Arc::new(RwLock::new(0)),
            summarization_threshold: 0.5,
            session_turns: Arc::new(RwLock::new(0)),
        }
    }
}

impl ContextEngine {
    pub fn new(max_tokens: usize) -> Self {
        Self {
            max_tokens,
            current_tokens: Arc::new(RwLock::new(0)),
            summarization_threshold: 0.5,
            session_turns: Arc::new(RwLock::new(0)),
        }
    }

    pub fn current_tokens(&self) -> usize {
        *self.current_tokens.read()
    }

    pub fn session_turns(&self) -> usize {
        *self.session_turns.read()
    }

    pub fn should_summarize(&self) -> bool {
        *self.current_tokens.read() > self.max_tokens / 2
    }

    pub fn should_force_summarize(&self) -> bool {
        *self.current_tokens.read() > self.max_tokens * 3 / 4
    }

    pub fn add_tokens(&self, count: usize) {
        *self.current_tokens.write() += count;
    }

    pub fn increment_turn(&self) {
        *self.session_turns.write() += 1;
    }

    pub fn reset_session(&self) {
        *self.current_tokens.write() = 0;
        *self.session_turns.write() = 0;
    }

    pub fn apply_summary(&self, summary: &SessionSummary) {
        *self.current_tokens.write() = summary.token_count;
    }

    /// Build full context for API call: system prompt + static prefix + history
    pub fn build_system_prompt(&self, static_prefix: &StaticPrefix, dynamic: &DynamicConstraints) -> String {
        let mut parts = Vec::new();

        // Static system prompt
        if !static_prefix.system_prompt.is_empty() {
            parts.push(static_prefix.system_prompt.clone());
        }

        // Tools section
        if !static_prefix.tools_section.is_empty() {
            parts.push(format!("\n# Available Tools\n{}", static_prefix.tools_section));
        }

        // Constraints section
        if !static_prefix.constraints_section.is_empty() {
            parts.push(format!("\n# Constraints\n{}", static_prefix.constraints_section));
        }

        // Dynamic constraints
        let dynamic_str = dynamic.render();
        if !dynamic_str.is_empty() {
            parts.push(format!("\n# Current Context\n{}", dynamic_str));
        }

        // Token budget warning
        let tokens = self.current_tokens();
        if tokens > self.max_tokens / 2 {
            parts.push(format!(
                "\n# Token Budget Warning\nCurrent session: ~{} tokens / {} max. Consider summarization.",
                tokens, self.max_tokens
            ));
        }

        parts.join("\n")
    }
}
