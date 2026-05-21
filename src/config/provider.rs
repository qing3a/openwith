//! API Provider definitions and configuration

use std::fmt;

/// Supported API providers
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiProvider {
    DeepSeek,
    Anthropic,
    OpenAI,
    OpenAICompatible,
    Ollama,
}

impl Default for ApiProvider {
    fn default() -> Self {
        Self::DeepSeek
    }
}

impl fmt::Display for ApiProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeepSeek => write!(f, "deepseek"),
            Self::Anthropic => write!(f, "anthropic"),
            Self::OpenAI => write!(f, "openai"),
            Self::OpenAICompatible => write!(f, "openai-compatible"),
            Self::Ollama => write!(f, "ollama"),
        }
    }
}

impl std::str::FromStr for ApiProvider {
    type Err = ();

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "deepseek" => Ok(Self::DeepSeek),
            "anthropic" => Ok(Self::Anthropic),
            "openai" => Ok(Self::OpenAI),
            "openai-compatible" | "openai_compatible" => Ok(Self::OpenAICompatible),
            "ollama" => Ok(Self::Ollama),
            _ => Err(()),
        }
    }
}

impl ApiProvider {
    /// Get API endpoint for this provider
    pub fn endpoint(&self) -> &'static str {
        match self {
            Self::DeepSeek => "https://api.deepseek.com/v1",
            Self::Anthropic => "https://api.anthropic.com/v1",
            Self::OpenAI => "https://api.openai.com/v1",
            Self::OpenAICompatible => "https://api.openai.com/v1",
            Self::Ollama => "http://localhost:11434/v1",
        }
    }

    /// Get default model for this provider
    pub fn default_model(&self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek-chat",
            Self::Anthropic => "claude-3-sonnet-20240229",
            Self::OpenAI => "gpt-4-turbo",
            Self::OpenAICompatible => "gpt-4",
            Self::Ollama => "llama3",
        }
    }

    /// Get list of available models for this provider
    pub fn available_models(&self) -> Vec<&'static str> {
        match self {
            Self::DeepSeek => vec![
                "deepseek-chat",
                "deepseek-coder",
            ],
            Self::Anthropic => vec![
                "claude-3-opus-20240229",
                "claude-3-sonnet-20240229",
                "claude-3-haiku-20240307",
            ],
            Self::OpenAI => vec![
                "gpt-4-turbo",
                "gpt-4",
                "gpt-3.5-turbo",
            ],
            Self::OpenAICompatible => vec![
                "gpt-4",
                "gpt-3.5-turbo",
                "custom-model",
            ],
            Self::Ollama => vec![
                "llama3",
                "llama3:70b",
                "codellama",
                "mistral",
            ],
        }
    }

    /// Get provider display name
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::DeepSeek => "DeepSeek",
            Self::Anthropic => "Anthropic (Claude)",
            Self::OpenAI => "OpenAI",
            Self::OpenAICompatible => "OpenAI Compatible",
            Self::Ollama => "Ollama (Local)",
        }
    }

    /// Check if this provider uses Anthropic-style messages
    pub fn is_anthropic_style(&self) -> bool {
        matches!(self, Self::Anthropic)
    }

    /// Get auth header name
    pub fn auth_header(&self) -> &'static str {
        match self {
            Self::Anthropic => "x-api-key",
            _ => "Authorization",
        }
    }

    /// Get auth header prefix (e.g., "Bearer " for OpenAI)
    pub fn auth_prefix(&self) -> &'static str {
        match self {
            Self::Anthropic => "",
            Self::Ollama => "",
            _ => "Bearer ",
        }
    }
}

/// Provider-specific configuration
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProviderConfig {
    /// API key (prefer environment variable in production)
    pub api_key: Option<String>,
    /// Model to use
    pub model: String,
    /// Temperature for generation (0.0 - 2.0)
    pub temperature: f32,
    /// Maximum tokens to generate
    pub max_tokens: usize,
    /// Request timeout in seconds
    pub timeout_secs: u64,
    /// Custom endpoint (for OpenAI compatible)
    pub custom_endpoint: Option<String>,
    /// Organization ID (OpenAI only)
    pub organization: Option<String>,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            api_key: None,
            model: "deepseek-chat".to_string(),
            temperature: 0.7,
            max_tokens: 4096,
            timeout_secs: 60,
            custom_endpoint: None,
            organization: None,
        }
    }
}

impl ProviderConfig {
    /// Create config for a specific provider with defaults
    pub fn for_provider(provider: ApiProvider) -> Self {
        Self {
            model: provider.default_model().to_string(),
            ..Default::default()
        }
    }

    /// Get effective endpoint
    pub fn endpoint(&self, provider: ApiProvider) -> String {
        self.custom_endpoint
            .clone()
            .unwrap_or_else(|| provider.endpoint().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_provider_endpoints() {
        assert!(ApiProvider::DeepSeek.endpoint().contains("deepseek"));
        assert!(ApiProvider::Anthropic.endpoint().contains("anthropic"));
    }

    #[test]
    fn test_default_models() {
        assert_eq!(ApiProvider::DeepSeek.default_model(), "deepseek-chat");
        assert_eq!(ApiProvider::Anthropic.default_model(), "claude-3-sonnet-20240229");
    }

    #[test]
    fn test_provider_display_name() {
        assert_eq!(ApiProvider::DeepSeek.display_name(), "DeepSeek");
        assert_eq!(ApiProvider::Ollama.display_name(), "Ollama (Local)");
    }

    #[test]
    fn test_anthropic_style() {
        assert!(ApiProvider::Anthropic.is_anthropic_style());
        assert!(!ApiProvider::DeepSeek.is_anthropic_style());
    }

    #[test]
    fn test_auth_headers() {
        assert_eq!(ApiProvider::Anthropic.auth_header(), "x-api-key");
        assert_eq!(ApiProvider::OpenAI.auth_header(), "Authorization");
    }

    #[test]
    fn test_provider_config_for() {
        let config = ProviderConfig::for_provider(ApiProvider::DeepSeek);
        assert_eq!(config.model, "deepseek-chat");
    }
}