//! Unified error types for rmconfluence.

use std::fmt;

#[derive(Debug)]
pub enum ConfluenceError {
    Config(String),
    Http(reqwest::Error),
    ApiError { status: u16, message: String },
    RateLimited { retry_after: Option<u64> },
    Parse(String),
}

impl fmt::Display for ConfluenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(msg) => write!(f, "configuration error: {msg}"),
            Self::Http(e) => write!(f, "HTTP error: {e}"),
            Self::ApiError { status, message } => write!(f, "Confluence API error ({status}): {message}"),
            Self::RateLimited { retry_after } => {
                write!(f, "rate limited")?;
                if let Some(secs) = retry_after {
                    write!(f, " (retry after {secs}s)")?;
                }
                Ok(())
            }
            Self::Parse(msg) => write!(f, "parse error: {msg}"),
        }
    }
}

impl std::error::Error for ConfluenceError {}

impl From<reqwest::Error> for ConfluenceError {
    fn from(e: reqwest::Error) -> Self {
        Self::Http(e)
    }
}

impl From<serde_json::Error> for ConfluenceError {
    fn from(e: serde_json::Error) -> Self {
        Self::Parse(e.to_string())
    }
}
