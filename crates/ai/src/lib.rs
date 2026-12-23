//! AI subsystem for Ansa: providers, sealed chat history, MCP and Quick Actions.
//!
//! The crate is platform-neutral and has no dependency on the UI. All state is
//! stored outside the main preferences database: settings and chats are sealed
//! through the vault, and API keys live in the OS vault as secrets. Nothing in
//! this crate is active while `AiConfig::enabled` is false.

pub mod attachments;
pub mod chat;
pub mod cli;
pub mod config;
pub mod error;
pub mod markdown;
pub mod mcp;
pub mod provider;
pub mod quick_actions;
pub mod search;
pub mod store;

pub use config::{
    AiConfig, BuiltinAction, CliConfig, CliFlavor, CliRestrictions, HeaderPair, McpAuthConfig,
    McpLimits, McpServerConfig, McpTransport, McpTrust, ModelCapabilities, ModelConfig, ModelRef,
    ProviderConfig, ProviderKind, QuickActionConfig, QuickActionOutput, QuickActionsConfig,
    ReasoningEffort, ReasoningLevel, ReopenRecent, RetentionPreset, SearchConfig, SearchEngine,
    TranslateEngine,
};
pub use error::{AiError, AiResult};
pub use store::{AiStore, KeyStatus};
