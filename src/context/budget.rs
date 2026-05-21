#[derive(Debug, Clone)]
pub struct TokenBudget {
    pub max_tokens: usize,
    pub used_tokens: usize,
    pub warning_threshold: f64,
    pub critical_threshold: f64,
}

impl Default for TokenBudget {
    fn default() -> Self {
        Self {
            max_tokens: 128_000,
            used_tokens: 0,
            warning_threshold: 0.7,
            critical_threshold: 0.9,
        }
    }
}

impl TokenBudget {
    pub fn new(max_tokens: usize) -> Self {
        Self {
            max_tokens,
            used_tokens: 0,
            ..Default::default()
        }
    }

    pub fn usage_ratio(&self) -> f64 {
        self.used_tokens as f64 / self.max_tokens as f64
    }

    pub fn is_warning(&self) -> bool {
        self.usage_ratio() >= self.warning_threshold
    }

    pub fn is_critical(&self) -> bool {
        self.usage_ratio() >= self.critical_threshold
    }

    pub fn can_add(&self, tokens: usize) -> bool {
        self.used_tokens + tokens <= self.max_tokens
    }

    pub fn allocate(&mut self, tokens: usize) {
        self.used_tokens += tokens;
    }

    pub fn deallocate(&mut self, tokens: usize) {
        self.used_tokens = self.used_tokens.saturating_sub(tokens);
    }
}
