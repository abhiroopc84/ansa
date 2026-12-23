//! Error type shared by the AI subsystem.

use std::fmt;

/// Result alias used across the crate.
pub type AiResult<T> = Result<T, AiError>;

/// Typed error for AI configuration, persistence and providers.
#[derive(Debug)]
pub enum AiError {
    /// Filesystem failure.
    Io(std::io::Error),
    /// Vault failure (keyring unavailable, locked or corrupt).
    Vault(String),
    /// Invalid configuration supplied by the user.
    InvalidConfig(String),
    /// Provider request or response failure.
    Provider(String),
    /// Feature is unavailable or refused.
    Unsupported(String),
    /// Requested item does not exist.
    NotFound(String),
    /// Operation exceeded a configured bound.
    Limit(String),
    /// Transport failure.
    Http(String),
    /// Serialization failure.
    Serialization(String),
    /// The AI subsystem is disabled.
    Disabled,
    /// Operation was cancelled.
    Cancelled,
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Vault(message) => write!(f, "vault error: {message}"),
            Self::InvalidConfig(message) => write!(f, "invalid AI configuration: {message}"),
            Self::Provider(message) => write!(f, "provider error: {message}"),
            Self::Unsupported(message) => write!(f, "unsupported: {message}"),
            Self::NotFound(message) => write!(f, "not found: {message}"),
            Self::Limit(message) => write!(f, "limit reached: {message}"),
            Self::Http(message) => write!(f, "network error: {message}"),
            Self::Serialization(message) => write!(f, "serialization error: {message}"),
            Self::Disabled => write!(f, "AI is disabled"),
            Self::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for AiError {}

impl From<std::io::Error> for AiError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for AiError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error.to_string())
    }
}

impl From<ansa_vault::VaultError> for AiError {
    fn from(error: ansa_vault::VaultError) -> Self {
        Self::Vault(error.to_string())
    }
}
