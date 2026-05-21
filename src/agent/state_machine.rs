#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Idle,
    Thinking,
    Acting,
    Output,
    Error,
}

impl Default for AgentState {
    fn default() -> Self {
        Self::Idle
    }
}
