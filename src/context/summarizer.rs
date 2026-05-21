use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub turns: usize,
    pub summary: String,
    pub token_count: usize,
}

impl SessionSummary {
    pub fn new(turns: usize, summary: &str, token_count: usize) -> Self {
        Self {
            turns,
            summary: summary.to_string(),
            token_count,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.summary.is_empty()
    }
}

pub struct Summarizer;

impl Summarizer {
    pub fn summarize(messages: &[String], _max_tokens: usize) -> SessionSummary {
        let total_tokens: usize = messages.iter().map(|m| m.len() / 4).sum();

        let summary = if messages.len() <= 4 {
            format!("[Early session: {} messages, ~{} tokens]", messages.len(), total_tokens)
        } else {
            // Extract key topics and patterns from recent messages
            let recent = &messages[messages.len().saturating_sub(6)..];
            let topics: Vec<&str> = recent
                .iter()
                .filter_map(|m| {
                    let trimmed = m.trim();
                    if trimmed.len() > 10 { Some(trimmed) } else { None }
                })
                .collect();

            if topics.is_empty() {
                format!("[Summary of {} messages, ~{} tokens]", messages.len(), total_tokens)
            } else {
                let topic_summary = topics
                    .iter()
                    .take(3)
                    .enumerate()
                    .map(|(i, t)| format!("{}. \"{}\"", i + 1, &t[..t.len().min(80)]))
                    .collect::<Vec<_>>()
                    .join("; ");

                format!(
                    "[Session: {} messages (~{} tokens). Recent topics: {}]",
                    messages.len(),
                    total_tokens,
                    topic_summary
                )
            }
        };

        SessionSummary::new(messages.len(), &summary, total_tokens)
    }
}
