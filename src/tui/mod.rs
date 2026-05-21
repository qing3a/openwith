pub mod renderer;
pub mod input;
pub mod components;
pub mod settings;

use anyhow::Result;
use crate::config::AppConfig;

pub async fn run(_mode: Option<String>, _model: Option<String>, config: &AppConfig) -> Result<()> {
    renderer::run_app(config).await
}
