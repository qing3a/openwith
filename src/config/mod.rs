//! Config module - API provider and application settings management

mod provider;

pub use provider::*;

/// Application configuration
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AppConfig {
    /// Current API provider
    pub provider: ApiProvider,
    /// Provider-specific settings
    pub provider_config: ProviderConfig,
    /// Global settings
    pub settings: GlobalSettings,
    /// Feature flags
    pub features: FeatureFlags,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            provider: ApiProvider::DeepSeek,
            provider_config: ProviderConfig::default(),
            settings: GlobalSettings::default(),
            features: FeatureFlags::default(),
        }
    }
}

impl AppConfig {
    /// Load configuration from file
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }

        let content = std::fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Save configuration to file
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let content = toml::to_string_pretty(self)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Load from default locations
    pub fn load_default() -> Self {
        // Check global config first (~/.harness/config.toml)
        let global_config = dirs::config_dir()
            .map(|p| p.join("harness").join("config.toml"))
            .unwrap_or_default();

        if global_config.exists() {
            Self::load(&global_config).unwrap_or_default()
        } else {
            // Check local config (.harness.toml in current dir)
            let local_config = std::path::Path::new(".harness.toml");
            if local_config.exists() {
                Self::load(local_config).unwrap_or_default()
            } else {
                Self::default()
            }
        }
    }

    /// Save to default location
    pub fn save_default(&self) -> anyhow::Result<()> {
        let path = dirs::config_dir()
            .map(|p| p.join("harness").join("config.toml"))
            .ok_or_else(|| anyhow::anyhow!("Cannot determine config directory"))?;

        self.save(&path)
    }

    /// Get API endpoint for current provider
    pub fn api_endpoint(&self) -> String {
        self.provider.endpoint().to_string()
    }

    /// Get API key from environment or config
    pub fn api_key(&self) -> Option<String> {
        // Check environment variables first (priority)
        let env_key = match self.provider {
            ApiProvider::DeepSeek => std::env::var("DEEPSEEK_API_KEY").ok(),
            ApiProvider::Anthropic => std::env::var("ANTHROPIC_API_KEY")
                .ok()
                .or_else(|| std::env::var("CLAUDE_API_KEY").ok()),
            ApiProvider::OpenAI => std::env::var("OPENAI_API_KEY").ok(),
            ApiProvider::OpenAICompatible => std::env::var("OPENAI_API_KEY").ok(),
            ApiProvider::Ollama => None,
        };

        if env_key.is_some() {
            return env_key;
        }

        // Fall back to config file key
        self.provider_config.api_key.clone()
    }

    /// Get model name for current provider
    pub fn model(&self) -> String {
        self.provider_config.model.clone()
    }
}

/// Global application settings
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GlobalSettings {
    /// Maximum token budget (default 32K)
    pub max_tokens: usize,
    /// Log level
    pub log_level: String,
    /// Working directory
    pub working_dir: Option<String>,
    /// Theme (light/dark/system)
    pub theme: String,
    /// Auto-save config
    pub auto_save: bool,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            max_tokens: 32_768,
            log_level: "info".to_string(),
            working_dir: None,
            theme: "dark".to_string(),
            auto_save: true,
        }
    }
}

/// Feature flags
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FeatureFlags {
    pub enable_streaming: bool,
    pub enable_mcp: bool,
    pub enable_file_watch: bool,
    pub enable_multi_agent: bool,
    pub enable_cost_tracking: bool,
}

impl Default for FeatureFlags {
    fn default() -> Self {
        Self {
            enable_streaming: true,
            enable_mcp: true,
            enable_file_watch: true,
            enable_multi_agent: false,
            enable_cost_tracking: true,
        }
    }
}

/// API request payload
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<usize>,
    pub stream: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// API response
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatResponse {
    pub id: String,
    pub model: String,
    pub choices: Vec<ChatChoice>,
    pub usage: Option<TokenUsage>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatChoice {
    pub message: ChatMessage,
    pub finish_reason: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TokenUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

/// Tool definition
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// Tool execution result
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ToolResult {
    pub success: bool,
    pub output: Option<String>,
    pub error: Option<String>,
    pub duration_ms: u64,
}

/// System status
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SystemStatus {
    pub version: String,
    pub provider: String,
    pub model: String,
    pub connected: bool,
    pub session_turns: usize,
    pub token_usage: usize,
    pub features: FeatureFlags,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = AppConfig::default();
        assert_eq!(config.provider, ApiProvider::DeepSeek);
        assert_eq!(config.settings.max_tokens, 32_768);
    }

    #[test]
    fn test_api_endpoint() {
        let config = AppConfig::default();
        assert!(config.api_endpoint().contains("deepseek"));
    }

    #[test]
    fn test_save_load() {
        let config = AppConfig::default();
        let temp_path = std::env::temp_dir().join("test_config.toml");

        config.save(&temp_path).unwrap();
        let loaded = AppConfig::load(&temp_path).unwrap();

        assert_eq!(loaded.provider, config.provider);
        std::fs::remove_file(temp_path).ok();
    }
}