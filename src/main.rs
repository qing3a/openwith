use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod agent;
mod api;
mod config;
mod context;
mod file_watch;
mod multi_agent;
mod tools;
mod tui;

use config::AppConfig;

static CONFIG: std::sync::OnceLock<AppConfig> = std::sync::OnceLock::new();

fn get_config() -> &'static AppConfig {
    CONFIG.get_or_init(|| AppConfig::load_default())
}

#[derive(Parser)]
#[command(name = "harness")]
#[command(about = "OpenWith Harness - AI coding assistant", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(long, env = "HARNESS_CONFIG_DIR")]
    config_dir: Option<PathBuf>,

    #[arg(long, env = "HARNESS_LOG_LEVEL", default_value = "info")]
    log_level: String,
}

#[derive(Subcommand)]
enum Commands {
    Serve {
        #[arg(long, default_value = "auto")]
        mode: Option<String>,

        #[arg(long)]
        model: Option<String>,
    },
    Daemon {
        #[arg(long)]
        port: Option<u16>,
    },
    Version {
        #[arg(short, long)]
        json: bool,
    },
    Config {
        #[arg(long)]
        get: Option<String>,

        #[arg(long)]
        set: Option<String>,

        #[arg(long)]
        save: bool,

        #[arg(long)]
        load: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    init_tracing(&cli.log_level);

    match cli.command {
        Commands::Serve { mode, model } => {
            tui::run(mode, model, get_config()).await?;
        }
        Commands::Daemon { port } => {
            api::daemon::start(port.unwrap_or(8080), get_config().clone()).await?;
        }
        Commands::Version { json } => {
            if json {
                println!(r#"{{"version": "{}"}}"#, env!("CARGO_PKG_VERSION"));
            } else {
                println!("harness {}", env!("CARGO_PKG_VERSION"));
            }
        }
        Commands::Config { get, set, save, load } => {
            let config = get_config();
            if let Some(key) = get {
                match key.as_str() {
                    "provider" => println!("{}", config.provider),
                    "model" => println!("{}", config.model()),
                    "endpoint" => println!("{}", config.api_endpoint()),
                    _ => {
                        eprintln!("Unknown config key: {}", key);
                        std::process::exit(1);
                    }
                }
            } else if save {
                config.save_default()?;
                println!("Config saved to default location");
            } else if load {
                let new_config = AppConfig::load_default();
                println!("Config loaded (provider: {}, model: {})", new_config.provider, new_config.model());
            } else {
                println!("Provider: {}", config.provider);
                println!("Model: {}", config.model());
                println!("Endpoint: {}", config.api_endpoint());
            }
        }
    }

    Ok(())
}

fn init_tracing(level: &str) {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(level));

    tracing_subscriber::registry()
        .with(env_filter)
        .with(tracing_subscriber::fmt::layer())
        .init();
}