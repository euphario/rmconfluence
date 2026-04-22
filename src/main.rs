//! rmconfluence — MCP server for Confluence Server (read + write).

mod confluence;
mod error;
mod format;
mod server;

use std::path::PathBuf;

use clap::Parser;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

use confluence::ConfluenceClient;
use server::RmconfluenceServer;

/// MCP server for Confluence Server
#[derive(Parser)]
#[command(name = "rmconfluence", version)]
struct Cli {
    /// Confluence base URL. Overrides CONFLUENCE_URL from .env.
    #[arg(long, env = "CONFLUENCE_URL")]
    url: Option<String>,

    /// Confluence Personal Access Token. Overrides CONFLUENCE_PAT from .env.
    #[arg(long, env = "CONFLUENCE_PAT")]
    pat: Option<String>,

    /// Default space key (e.g. "PM" or "~heloin"). Overrides CONFLUENCE_SPACE from .env.
    #[arg(long, env = "CONFLUENCE_SPACE")]
    space: Option<String>,

    /// Path to additional .env file (optional)
    #[arg(long)]
    env_file: Option<String>,
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(rest)
    } else {
        PathBuf::from(path)
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::from_filename(".env");
    let _ = dotenvy::from_path(expand_tilde("~/.config/clio/.env"));

    let cli = Cli::parse();

    if let Some(ref env_file) = cli.env_file {
        let _ = dotenvy::from_path(expand_tilde(env_file));
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(tracing::Level::INFO.into()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let url = cli
        .url
        .or_else(|| std::env::var("CONFLUENCE_URL").ok())
        .ok_or_else(|| anyhow::anyhow!("CONFLUENCE_URL not set (use --url or .env file)"))?;

    let pat = cli
        .pat
        .or_else(|| std::env::var("CONFLUENCE_PAT").ok())
        .ok_or_else(|| anyhow::anyhow!("CONFLUENCE_PAT not set (use --pat or .env file)"))?;

    tracing::info!(url = %url, "starting rmconfluence");

    let client = ConfluenceClient::new(&url, &pat)?;
    let server = RmconfluenceServer::new(client, cli.space)
        .serve(stdio())
        .await?;

    server.waiting().await?;
    Ok(())
}
