//! AI configuration types, defaults and validation.
//!
//! Configuration is stored in a vault-sealed file and is excluded from
//! database backups by construction. Secrets (API keys, search keys, MCP
//! credentials) never live here: only a fingerprint of the base URL each key is
//! bound to is recorded.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::{Host, Url};

use crate::error::{AiError, AiResult};

/// Current configuration schema version.
pub const CONFIG_VERSION: u32 = 1;
/// Maximum number of configured providers.
pub const MAX_PROVIDERS: usize = 32;
/// Maximum number of models per provider.
pub const MAX_MODELS_PER_PROVIDER: usize = 64;
/// Maximum extra headers per provider.
pub const MAX_EXTRA_HEADERS: usize = 16;
/// Maximum configured MCP servers.
pub const MAX_MCP_SERVERS: usize = 32;
/// Maximum number of Quick Actions.
pub const MAX_QUICK_ACTIONS: usize = 64;
/// Maximum characters in a system prompt/instruction.
pub const MAX_SYSTEM_PROMPT_CHARS: usize = 16_000;

/// Provider transport family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    Gemini,
    OpenRouter,
    OpenAiCompatible,
    Ollama,
    Cli,
}

impl ProviderKind {
    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic",
            Self::Gemini => "Gemini",
            Self::OpenRouter => "OpenRouter",
            Self::OpenAiCompatible => "OpenAI-compatible",
            Self::Ollama => "Ollama (on-device)",
            Self::Cli => "CLI",
        }
    }

    /// Whether this kind talks HTTP to an API endpoint.
    pub fn is_api(self) -> bool {
        !matches!(self, Self::Cli)
    }

    /// Default base URL (empty for CLI providers).
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::OpenAiCompatible => "http://127.0.0.1:8080/v1",
            Self::Ollama => "http://127.0.0.1:11434/v1",
            Self::Cli => "",
        }
    }
}

/// CLI provider flavor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliFlavor {
    Codex,
    Claude,
    Grok,
    OpenCode,
    Cursor,
}

impl CliFlavor {
    /// Default executable name (searched on PATH).
    pub fn default_command(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Grok => "grok",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor-agent",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude",
            Self::Grok => "Grok",
            Self::OpenCode => "OpenCode",
            Self::Cursor => "Cursor",
        }
    }

    /// Whether MCP tools may be offered to this CLI model.
    pub fn supports_tools(self) -> bool {
        matches!(self, Self::Codex | Self::Claude)
    }
}

/// Sandbox restrictions applied to CLI providers. All default to the safe
/// state: built-in tools, shell and file writes are disabled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CliRestrictions {
    /// Disable built-in provider tools.
    pub disable_tools: bool,
    /// Disable shell execution.
    pub disable_shell: bool,
    /// Restrict file access to the ephemeral per-reply directory.
    pub restrict_files: bool,
    /// Force Cursor's Ask (read-only) mode.
    pub cursor_ask_mode: bool,
    /// MCP policy passed to the CLI: `deny` strips MCP configuration.
    pub deny_mcp: bool,
}

impl Default for CliRestrictions {
    fn default() -> Self {
        Self {
            disable_tools: true,
            disable_shell: true,
            restrict_files: true,
            cursor_ask_mode: true,
            deny_mcp: true,
        }
    }
}

/// CLI provider configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CliConfig {
    /// Flavor of the CLI.
    pub flavor: CliFlavor,
    /// Custom command path; `None` searches PATH for the default command.
    pub command: Option<String>,
    /// Extra environment variables added to the child process.
    pub env: BTreeMap<String, String>,
    /// Tool/file/shell restrictions.
    pub restrictions: CliRestrictions,
}

impl Default for CliConfig {
    fn default() -> Self {
        Self {
            flavor: CliFlavor::Codex,
            command: None,
            env: BTreeMap::new(),
            restrictions: CliRestrictions::default(),
        }
    }
}

/// Extra HTTP header sent with provider requests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderPair {
    /// Header name.
    pub name: String,
    /// Header value; never a credential (credentials belong in the vault).
    pub value: String,
}

/// Reasoning effort menu values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningEffort {
    /// Let the provider/model decide.
    #[default]
    Auto,
    Off,
    Low,
    Medium,
    High,
}

impl ReasoningEffort {
    /// Short label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Off => "Off",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }
}

/// Per-model reasoning levels advertised by the provider integration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningLevel {
    Off,
    Low,
    Medium,
    High,
}

/// Capability table entry for a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCapabilities {
    pub text: bool,
    pub images: bool,
    pub pdf: bool,
    pub tools: bool,
    pub reasoning: bool,
    pub web_search: bool,
}

impl Default for ModelCapabilities {
    fn default() -> Self {
        Self {
            text: true,
            images: false,
            pdf: false,
            tools: false,
            reasoning: false,
            web_search: false,
        }
    }
}

/// Explicit per-model capability overrides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CapabilityOverride {
    pub images: Option<bool>,
    pub pdf: Option<bool>,
    pub tools: Option<bool>,
    pub reasoning: Option<bool>,
}

/// One model listed under a provider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelConfig {
    /// Provider model identifier.
    pub id: String,
    /// Display label.
    pub label: String,
    /// Whether the model is offered in pickers.
    pub enabled: bool,
    /// Context window in tokens.
    pub context_window: u32,
    /// USD per million input tokens.
    pub input_cost_per_million: f64,
    /// USD per million output tokens.
    pub output_cost_per_million: f64,
    /// Reasoning levels the model accepts.
    pub reasoning_levels: Vec<ReasoningLevel>,
    /// Optional capability overrides.
    pub capability_override: Option<CapabilityOverride>,
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            enabled: true,
            context_window: 128_000,
            input_cost_per_million: 0.0,
            output_cost_per_million: 0.0,
            reasoning_levels: Vec::new(),
            capability_override: None,
        }
    }
}

impl ModelConfig {
    /// Build a model entry with a label matching the id.
    pub fn new(id: &str, context_window: u32, input: f64, output: f64) -> Self {
        Self {
            id: id.to_owned(),
            label: id.to_owned(),
            enabled: true,
            context_window,
            input_cost_per_million: input,
            output_cost_per_million: output,
            reasoning_levels: Vec::new(),
            capability_override: None,
        }
    }

    /// Add reasoning levels.
    pub fn with_reasoning(mut self, levels: &[ReasoningLevel]) -> Self {
        self.reasoning_levels = levels.to_vec();
        self
    }
}

/// Reference to one provider + model pair.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModelRef {
    pub provider_id: String,
    pub model_id: String,
}

impl ModelRef {
    pub fn new(provider_id: &str, model_id: &str) -> Self {
        Self {
            provider_id: provider_id.to_owned(),
            model_id: model_id.to_owned(),
        }
    }
}

/// One configured provider connection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfig {
    /// Stable slug.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Transport family.
    pub kind: ProviderKind,
    /// Enabled switch.
    pub enabled: bool,
    /// Base URL (HTTP API kinds only).
    pub base_url: String,
    /// Extra request headers.
    pub extra_headers: Vec<HeaderPair>,
    /// Known/selected models.
    pub models: Vec<ModelConfig>,
    /// Allow listing models with the stored key.
    pub list_models_on_key: bool,
    /// SHA-256 prefix of the normalized base URL the stored key is bound to.
    pub key_base_url_fingerprint: Option<String>,
    /// Allow no API key (loopback servers only).
    pub allow_missing_key: bool,
    /// CLI settings when `kind == Cli`.
    pub cli: Option<CliConfig>,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: ProviderKind::OpenAi,
            enabled: false,
            base_url: String::new(),
            extra_headers: Vec::new(),
            models: Vec::new(),
            list_models_on_key: false,
            key_base_url_fingerprint: None,
            allow_missing_key: false,
            cli: None,
        }
    }
}

impl ProviderConfig {
    /// Create a disabled provider preset.
    pub fn preset(kind: ProviderKind) -> Self {
        let id = match kind {
            ProviderKind::OpenAi => "openai",
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::Gemini => "gemini",
            ProviderKind::OpenRouter => "openrouter",
            ProviderKind::OpenAiCompatible => "local-openai",
            ProviderKind::Ollama => "ollama",
            ProviderKind::Cli => "cli",
        };
        Self {
            id: id.to_owned(),
            name: kind.label().to_owned(),
            kind,
            enabled: false,
            base_url: kind.default_base_url().to_owned(),
            extra_headers: Vec::new(),
            models: preset_models(kind),
            list_models_on_key: false,
            key_base_url_fingerprint: None,
            allow_missing_key: matches!(kind, ProviderKind::Ollama),
            cli: None,
        }
    }

    /// Create a disabled CLI provider preset.
    pub fn cli_preset(flavor: CliFlavor) -> Self {
        let id = format!(
            "cli-{}",
            match flavor {
                CliFlavor::Codex => "codex",
                CliFlavor::Claude => "claude",
                CliFlavor::Grok => "grok",
                CliFlavor::OpenCode => "opencode",
                CliFlavor::Cursor => "cursor",
            }
        );
        Self {
            id,
            name: format!("{} (CLI)", flavor.label()),
            kind: ProviderKind::Cli,
            enabled: false,
            base_url: String::new(),
            extra_headers: Vec::new(),
            models: vec![ModelConfig::new("default", 200_000, 0.0, 0.0)],
            list_models_on_key: false,
            key_base_url_fingerprint: None,
            allow_missing_key: true,
            cli: Some(CliConfig {
                flavor,
                ..CliConfig::default()
            }),
        }
    }

    /// Whether the provider's base URL is loopback.
    pub fn is_loopback(&self) -> bool {
        Url::parse(&self.base_url)
            .ok()
            .and_then(|url| url.host().map(|host| host_is_loopback(&host)))
            .unwrap_or(false)
    }

    /// Effective capabilities for one of this provider's models.
    pub fn capabilities_for(&self, model: &ModelConfig) -> ModelCapabilities {
        let mut caps = base_capabilities(
            self.kind,
            self.cli.as_ref().map(|cli| cli.flavor),
            &model.id,
        );
        if let Some(overrides) = model.capability_override {
            if let Some(value) = overrides.images {
                caps.images = value;
            }
            if let Some(value) = overrides.pdf {
                caps.pdf = value;
            }
            if let Some(value) = overrides.tools {
                caps.tools = value;
            }
            if let Some(value) = overrides.reasoning {
                caps.reasoning = value;
            }
        }
        caps
    }
}

/// Base capability table before explicit overrides.
pub fn base_capabilities(
    kind: ProviderKind,
    flavor: Option<CliFlavor>,
    model_id: &str,
) -> ModelCapabilities {
    let id = model_id.to_ascii_lowercase();
    let mut caps = ModelCapabilities {
        text: true,
        images: false,
        pdf: false,
        tools: false,
        reasoning: false,
        web_search: true,
    };
    match kind {
        ProviderKind::OpenAi => {
            caps.images = id.starts_with("gpt-4o")
                || id.starts_with("gpt-4.1")
                || id.starts_with("gpt-5")
                || id.starts_with("o3")
                || id.starts_with("o4");
            caps.pdf = false;
            caps.tools = true;
            caps.reasoning = id.starts_with("o1")
                || id.starts_with("o3")
                || id.starts_with("o4")
                || id.starts_with("gpt-5");
        }
        ProviderKind::Anthropic => {
            caps.images = id.starts_with("claude-3")
                || id.starts_with("claude-4")
                || id.starts_with("claude-sonnet")
                || id.starts_with("claude-opus")
                || id.starts_with("claude-haiku");
            caps.pdf = caps.images;
            caps.tools = true;
            caps.reasoning = caps.images;
        }
        ProviderKind::Gemini => {
            caps.images = true;
            caps.pdf = true;
            caps.tools = true;
            caps.reasoning = id.starts_with("gemini-2") || id.starts_with("gemini-3");
        }
        ProviderKind::OpenRouter => {
            caps.images = id.contains("gpt-4o")
                || id.contains("gpt-4.1")
                || id.contains("claude")
                || id.contains("gemini")
                || id.contains("vision")
                || id.contains("llava");
            caps.pdf = id.contains("claude") || id.contains("gemini");
            caps.tools = true;
            caps.reasoning = id.contains("o3")
                || id.contains("o4")
                || id.contains("thinking")
                || id.contains("reason");
        }
        ProviderKind::OpenAiCompatible => {
            caps.images = false;
            caps.pdf = false;
            caps.tools = true;
            caps.reasoning = false;
        }
        ProviderKind::Ollama => {
            caps.images = id.contains("llava")
                || id.contains("vision")
                || id.contains("bakllava")
                || id.contains("moondream")
                || id.contains("gemma3")
                || id.contains("minicpm-v")
                || id.contains("qwen2.5-vl");
            caps.pdf = false;
            caps.tools = false;
            caps.reasoning = id.contains("r1") || id.contains("reason");
        }
        ProviderKind::Cli => {
            // Only Codex and Claude CLI adapters may receive MCP tools.
            caps.images = false;
            caps.pdf = false;
            caps.tools = flavor.is_some_and(CliFlavor::supports_tools);
            caps.reasoning = true;
            caps.web_search = false;
        }
    }
    caps
}

fn preset_models(kind: ProviderKind) -> Vec<ModelConfig> {
    let all = [
        ReasoningLevel::Off,
        ReasoningLevel::Low,
        ReasoningLevel::Medium,
        ReasoningLevel::High,
    ];
    let low_high = [
        ReasoningLevel::Low,
        ReasoningLevel::Medium,
        ReasoningLevel::High,
    ];
    match kind {
        ProviderKind::OpenAi => vec![
            ModelConfig::new("gpt-4.1", 1_047_576, 2.0, 8.0),
            ModelConfig::new("gpt-4.1-mini", 1_047_576, 0.4, 1.6),
            ModelConfig::new("o3", 200_000, 2.0, 8.0).with_reasoning(&low_high),
            ModelConfig::new("o4-mini", 200_000, 1.1, 4.4).with_reasoning(&low_high),
        ],
        ProviderKind::Anthropic => vec![
            ModelConfig::new("claude-sonnet-4-5", 200_000, 3.0, 15.0).with_reasoning(&all),
            ModelConfig::new("claude-opus-4-1", 200_000, 15.0, 75.0).with_reasoning(&all),
            ModelConfig::new("claude-haiku-4-5", 200_000, 1.0, 5.0).with_reasoning(&all),
        ],
        ProviderKind::Gemini => vec![
            ModelConfig::new("gemini-2.5-pro", 1_048_576, 1.25, 10.0).with_reasoning(&low_high),
            ModelConfig::new("gemini-2.5-flash", 1_048_576, 0.3, 2.5).with_reasoning(&low_high),
        ],
        ProviderKind::OpenRouter => vec![
            ModelConfig::new("openai/gpt-4.1", 1_047_576, 2.0, 8.0),
            ModelConfig::new("anthropic/claude-sonnet-4.5", 200_000, 3.0, 15.0)
                .with_reasoning(&all),
            ModelConfig::new("google/gemini-2.5-pro", 1_048_576, 1.25, 10.0)
                .with_reasoning(&low_high),
        ],
        ProviderKind::OpenAiCompatible => Vec::new(),
        ProviderKind::Ollama => vec![
            ModelConfig::new("llama3.2", 131_072, 0.0, 0.0),
            ModelConfig::new("qwen2.5", 32_768, 0.0, 0.0),
            ModelConfig::new("llava", 32_768, 0.0, 0.0),
        ],
        ProviderKind::Cli => vec![ModelConfig::new("default", 200_000, 0.0, 0.0)],
    }
}

/// Web search provider integration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    Brave,
    Tavily,
    Searxng,
    Custom,
}

impl SearchEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::Brave => "Brave Search",
            Self::Tavily => "Tavily",
            Self::Searxng => "SearXNG",
            Self::Custom => "Custom",
        }
    }

    pub fn default_endpoint(self) -> &'static str {
        match self {
            Self::Brave => "https://api.search.brave.com/res/v1/web/search",
            Self::Tavily => "https://api.tavily.com/search",
            Self::Searxng => "http://127.0.0.1:8080/search",
            Self::Custom => "",
        }
    }

    /// Whether the engine requires an API key in the vault.
    pub fn requires_key(self) -> bool {
        matches!(self, Self::Brave | Self::Tavily)
    }
}

/// Web search integration settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchConfig {
    pub engine: SearchEngine,
    pub endpoint: String,
    pub key_base_url_fingerprint: Option<String>,
    pub max_results: u8,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            engine: SearchEngine::Brave,
            endpoint: SearchEngine::Brave.default_endpoint().to_owned(),
            key_base_url_fingerprint: None,
            max_results: 5,
        }
    }
}

/// Chat retention presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RetentionPreset {
    #[default]
    SevenDays,
    ThirtyDays,
    ThreeMonths,
    Forever,
}

impl RetentionPreset {
    /// Retention window in milliseconds, or `None` for Forever.
    pub fn window_ms(self) -> Option<u64> {
        match self {
            Self::SevenDays => Some(7 * 24 * 60 * 60 * 1000),
            Self::ThirtyDays => Some(30 * 24 * 60 * 60 * 1000),
            Self::ThreeMonths => Some(90 * 24 * 60 * 60 * 1000),
            Self::Forever => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SevenDays => "7 days",
            Self::ThirtyDays => "30 days",
            Self::ThreeMonths => "3 months",
            Self::Forever => "Forever",
        }
    }
}

/// How long a closed AI Chat session is restored on reopen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReopenRecent {
    #[default]
    Never,
    TwoMinutes,
    FiveMinutes,
    TenMinutes,
    ThirtyMinutes,
}

impl ReopenRecent {
    /// Window in seconds.
    pub fn window_secs(self) -> Option<u64> {
        match self {
            Self::Never => None,
            Self::TwoMinutes => Some(120),
            Self::FiveMinutes => Some(300),
            Self::TenMinutes => Some(600),
            Self::ThirtyMinutes => Some(1800),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::TwoMinutes => "2 min",
            Self::FiveMinutes => "5 min",
            Self::TenMinutes => "10 min",
            Self::ThirtyMinutes => "30 min",
        }
    }
}

/// MCP trust model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum McpTrust {
    #[default]
    AskEachChat,
    AlwaysAllow,
    NeverAllow,
}

/// MCP resource bounds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpLimits {
    /// Maximum tool-call rounds per user message.
    pub max_tool_rounds: u32,
    /// Maximum bytes kept from one tool result.
    pub max_tool_result_bytes: usize,
    /// Maximum tool calls executed per round.
    pub max_tool_calls_per_round: u32,
    /// Server start timeout.
    pub start_timeout_secs: u32,
    /// Server stop timeout.
    pub stop_timeout_secs: u32,
}

impl Default for McpLimits {
    fn default() -> Self {
        Self {
            max_tool_rounds: 8,
            max_tool_result_bytes: 65_536,
            max_tool_calls_per_round: 8,
            start_timeout_secs: 20,
            stop_timeout_secs: 5,
        }
    }
}

/// MCP server transport.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpTransport {
    Http {
        url: String,
    },
    Command {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
    },
}

/// MCP authentication mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpAuthConfig {
    None,
    Header {
        name: String,
        #[serde(default)]
        secret_alias: Option<String>,
    },
    OAuth {
        auth_url: String,
        token_url: String,
        client_id: String,
        #[serde(default)]
        scopes: Vec<String>,
        redirect_port: u16,
    },
}

/// One configured MCP server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub handle: String,
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
    pub transport: McpTransport,
    #[serde(default = "default_auth")]
    pub auth: McpAuthConfig,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u32,
    #[serde(default = "default_timeout")]
    pub start_timeout_secs: u32,
}

fn default_auth() -> McpAuthConfig {
    McpAuthConfig::None
}

fn default_timeout() -> u32 {
    30
}

/// Built-in Quick Action identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinAction {
    FixGrammar,
    Rewrite,
    Translate,
    Summarize,
}

/// Where a Quick Action result is presented.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickActionOutput {
    Replace,
    Preview,
    Panel,
}

/// Translation engine choice. There is no dependency on a Windows offline
/// translation pack; `LocalOllama` uses a loopback Ollama model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TranslateEngine {
    #[default]
    Model,
    LocalOllama,
}

/// One Quick Action definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickActionConfig {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub prompt: String,
    #[serde(default)]
    pub builtin: Option<BuiltinAction>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub model: Option<ModelRef>,
    #[serde(default)]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(default)]
    pub shortcut: Option<String>,
    pub output: QuickActionOutput,
}

fn default_true() -> bool {
    true
}

/// Quick Actions settings (stored sealed, excluded from backups).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickActionsConfig {
    pub enabled: bool,
    pub shared_model: Option<ModelRef>,
    pub reasoning_effort: ReasoningEffort,
    pub translate_engine: TranslateEngine,
    pub translate_target: String,
    pub actions: Vec<QuickActionConfig>,
}

impl Default for QuickActionsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            shared_model: None,
            reasoning_effort: ReasoningEffort::Auto,
            translate_engine: TranslateEngine::Model,
            translate_target: "English".to_owned(),
            actions: crate::quick_actions::default_actions(),
        }
    }
}

/// Complete AI configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub version: u32,
    /// Master switch. Off by default: no commands, no chat history.
    pub enabled: bool,
    pub providers: Vec<ProviderConfig>,
    pub default_model: Option<ModelRef>,
    pub action_models: BTreeMap<String, ModelRef>,
    pub reasoning_effort: ReasoningEffort,
    /// Opt-in web search. Off by default.
    pub web_search: bool,
    pub search: SearchConfig,
    pub suggested_replies: bool,
    /// Include a system prompt at all.
    pub system_prompt_enabled: bool,
    pub custom_instructions: String,
    pub include_location_note: bool,
    pub location_note: String,
    /// Blur the system prompt in Settings until revealed.
    pub hide_system_prompt: bool,
    pub retention: RetentionPreset,
    pub reopen_recent: ReopenRecent,
    /// MCP switch. Off by default.
    pub mcp_enabled: bool,
    pub mcp_trust: McpTrust,
    pub mcp_limits: McpLimits,
    pub mcp_servers: Vec<McpServerConfig>,
    pub quick_actions: QuickActionsConfig,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            enabled: false,
            providers: default_providers(),
            default_model: None,
            action_models: BTreeMap::new(),
            reasoning_effort: ReasoningEffort::Auto,
            web_search: false,
            search: SearchConfig::default(),
            suggested_replies: true,
            system_prompt_enabled: true,
            custom_instructions: String::new(),
            include_location_note: true,
            location_note: String::new(),
            hide_system_prompt: true,
            retention: RetentionPreset::SevenDays,
            reopen_recent: ReopenRecent::Never,
            mcp_enabled: false,
            mcp_trust: McpTrust::AskEachChat,
            mcp_limits: McpLimits::default(),
            mcp_servers: Vec::new(),
            quick_actions: QuickActionsConfig::default(),
        }
    }
}

fn default_providers() -> Vec<ProviderConfig> {
    vec![
        ProviderConfig::preset(ProviderKind::OpenAi),
        ProviderConfig::preset(ProviderKind::Anthropic),
        ProviderConfig::preset(ProviderKind::Gemini),
        ProviderConfig::preset(ProviderKind::OpenRouter),
        ProviderConfig::preset(ProviderKind::OpenAiCompatible),
        ProviderConfig::preset(ProviderKind::Ollama),
        ProviderConfig::cli_preset(CliFlavor::Codex),
        ProviderConfig::cli_preset(CliFlavor::Claude),
        ProviderConfig::cli_preset(CliFlavor::Grok),
        ProviderConfig::cli_preset(CliFlavor::OpenCode),
        ProviderConfig::cli_preset(CliFlavor::Cursor),
    ]
}

impl AiConfig {
    /// Find a provider by id.
    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|provider| provider.id == id)
    }

    /// Find a provider and model for a reference.
    pub fn resolve_model(&self, model: &ModelRef) -> Option<(&ProviderConfig, &ModelConfig)> {
        let provider = self.provider(&model.provider_id)?;
        let entry = provider
            .models
            .iter()
            .find(|entry| entry.id == model.model_id)?;
        Some((provider, entry))
    }

    /// All models that are enabled and belong to enabled providers.
    pub fn available_models(&self) -> Vec<(&ProviderConfig, &ModelConfig)> {
        let mut out = Vec::new();
        for provider in &self.providers {
            if !provider.enabled {
                continue;
            }
            for model in &provider.models {
                if model.enabled {
                    out.push((provider, model));
                }
            }
        }
        out
    }

    /// The model used when none is specified (default model, else first
    /// available).
    pub fn effective_default_model(&self) -> Option<(&ProviderConfig, &ModelConfig)> {
        if let Some(reference) = &self.default_model
            && let Some((provider, model)) = self.resolve_model(reference)
            && provider.enabled
            && model.enabled
        {
            return Some((provider, model));
        }
        self.available_models().into_iter().next()
    }

    /// Model override for a named action (e.g. `"quick-ai"`, `"quick-action:fix-grammar"`).
    pub fn model_for_action(&self, action: &str) -> Option<(&ProviderConfig, &ModelConfig)> {
        if let Some(reference) = self.action_models.get(action)
            && let Some((provider, model)) = self.resolve_model(reference)
            && provider.enabled
            && model.enabled
        {
            return Some((provider, model));
        }
        self.effective_default_model()
    }

    /// Build the system prompt, honoring the off switch and location note.
    pub fn system_prompt(&self) -> Option<String> {
        if !self.system_prompt_enabled {
            return None;
        }
        let mut parts = Vec::new();
        let custom = self.custom_instructions.trim();
        if !custom.is_empty() {
            parts.push(custom.to_owned());
        }
        if self.include_location_note {
            let note = self.location_note.trim();
            if !note.is_empty() {
                parts.push(format!("User location note: {note}"));
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n\n"))
        }
    }
}

/// Validate the whole configuration, including nested servers and actions.
pub fn validate_config(config: &AiConfig) -> AiResult<()> {
    if config.version != CONFIG_VERSION {
        return Err(AiError::InvalidConfig(format!(
            "unsupported AI config version {}",
            config.version
        )));
    }
    if config.custom_instructions.chars().count() > MAX_SYSTEM_PROMPT_CHARS {
        return Err(AiError::InvalidConfig(
            "custom instructions exceed the maximum length".to_owned(),
        ));
    }
    if config.location_note.chars().count() > 512 {
        return Err(AiError::InvalidConfig(
            "location note exceeds 512 characters".to_owned(),
        ));
    }
    if config.providers.len() > MAX_PROVIDERS {
        return Err(AiError::InvalidConfig(
            "too many providers configured".to_owned(),
        ));
    }
    let mut seen_ids = Vec::new();
    for provider in &config.providers {
        validate_provider(provider)?;
        if seen_ids.contains(&provider.id) {
            return Err(AiError::InvalidConfig(format!(
                "duplicate provider id {:?}",
                provider.id
            )));
        }
        seen_ids.push(provider.id.clone());
    }
    if let Some(reference) = &config.default_model {
        check_model_ref(config, reference, "default model")?;
    }
    for (action, reference) in &config.action_models {
        check_model_ref(config, reference, &format!("action model {action:?}"))?;
    }
    validate_search(&config.search)?;
    validate_mcp(config)?;
    crate::quick_actions::validate_quick_actions(&config.quick_actions)?;
    Ok(())
}

fn check_model_ref(config: &AiConfig, reference: &ModelRef, label: &str) -> AiResult<()> {
    let Some(provider) = config.provider(&reference.provider_id) else {
        return Err(AiError::InvalidConfig(format!(
            "{label} references unknown provider {:?}",
            reference.provider_id
        )));
    };
    if !provider.enabled {
        return Err(AiError::InvalidConfig(format!(
            "{label} references disabled provider {:?}",
            provider.id
        )));
    }
    let Some(model) = provider
        .models
        .iter()
        .find(|model| model.id == reference.model_id)
    else {
        return Err(AiError::InvalidConfig(format!(
            "{label} references unknown model {:?}",
            reference.model_id
        )));
    };
    if !model.enabled {
        return Err(AiError::InvalidConfig(format!(
            "{label} references disabled model {:?}",
            reference.model_id
        )));
    }
    Ok(())
}

/// Validate one provider entry.
pub fn validate_provider(provider: &ProviderConfig) -> AiResult<()> {
    if !is_slug(&provider.id, 48) {
        return Err(AiError::InvalidConfig(format!(
            "provider id {:?} must be 1-48 lowercase letters, digits, '-' or '_'",
            provider.id
        )));
    }
    if provider.name.trim().is_empty() || provider.name.chars().count() > 80 {
        return Err(AiError::InvalidConfig(format!(
            "provider {:?} needs a name of at most 80 characters",
            provider.id
        )));
    }
    if provider.models.len() > MAX_MODELS_PER_PROVIDER {
        return Err(AiError::InvalidConfig(format!(
            "provider {:?} has too many models",
            provider.id
        )));
    }
    let mut model_ids = Vec::new();
    for model in &provider.models {
        if model.id.trim().is_empty() || model.id.chars().any(char::is_control) {
            return Err(AiError::InvalidConfig(format!(
                "provider {:?} has a model with an empty id",
                provider.id
            )));
        }
        if model_ids.contains(&model.id) {
            return Err(AiError::InvalidConfig(format!(
                "provider {:?} has duplicate model {:?}",
                provider.id, model.id
            )));
        }
        if model.context_window == 0 || model.context_window > 10_000_000 {
            return Err(AiError::InvalidConfig(format!(
                "model {:?} has an invalid context window",
                model.id
            )));
        }
        if !model.input_cost_per_million.is_finite()
            || !model.output_cost_per_million.is_finite()
            || model.input_cost_per_million < 0.0
            || model.output_cost_per_million < 0.0
        {
            return Err(AiError::InvalidConfig(format!(
                "model {:?} has invalid pricing",
                model.id
            )));
        }
        model_ids.push(model.id.clone());
    }
    if provider.kind == ProviderKind::Cli {
        let Some(cli) = provider.cli.as_ref() else {
            return Err(AiError::InvalidConfig(format!(
                "CLI provider {:?} is missing its CLI settings",
                provider.id
            )));
        };
        if let Some(command) = &cli.command
            && (command.trim().is_empty() || command.chars().any(char::is_control))
        {
            return Err(AiError::InvalidConfig(format!(
                "CLI provider {:?} has an invalid command path",
                provider.id
            )));
        }
        for (name, value) in &cli.env {
            validate_env_name(name)?;
            if value.chars().any(char::is_control) {
                return Err(AiError::InvalidConfig(format!(
                    "environment variable {name:?} contains control characters"
                )));
            }
        }
    } else {
        if provider.cli.is_some() {
            return Err(AiError::InvalidConfig(format!(
                "API provider {:?} must not carry CLI settings",
                provider.id
            )));
        }
        normalize_base_url(&provider.base_url).map_err(|error| {
            AiError::InvalidConfig(format!("provider {:?}: {error}", provider.id))
        })?;
        if provider.extra_headers.len() > MAX_EXTRA_HEADERS {
            return Err(AiError::InvalidConfig(format!(
                "provider {:?} has too many extra headers",
                provider.id
            )));
        }
        for header in &provider.extra_headers {
            validate_extra_header(header).map_err(|error| {
                AiError::InvalidConfig(format!("provider {:?}: {error}", provider.id))
            })?;
        }
        if provider.allow_missing_key && !provider.is_loopback() {
            return Err(AiError::InvalidConfig(format!(
                "provider {:?}: a missing API key is only allowed for loopback base URLs",
                provider.id
            )));
        }
    }
    Ok(())
}

/// Normalize and validate a provider/search base URL.
///
/// HTTPS is required for every non-loopback host. Plain HTTP is accepted only
/// for loopback hosts (`localhost`, `127.0.0.0/8`, `::1`). Credentials, query
/// strings and fragments are refused.
pub fn normalize_base_url(raw: &str) -> AiResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AiError::InvalidConfig(
            "base URL must not be empty".to_owned(),
        ));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(AiError::InvalidConfig(
            "base URL must not contain whitespace".to_owned(),
        ));
    }
    let url = Url::parse(trimmed)
        .map_err(|_| AiError::InvalidConfig("base URL is not a valid URL".to_owned()))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AiError::InvalidConfig(
            "base URL must not contain credentials".to_owned(),
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AiError::InvalidConfig(
            "base URL must not contain a query string or fragment".to_owned(),
        ));
    }
    let host = url
        .host()
        .ok_or_else(|| AiError::InvalidConfig("base URL has no host".to_owned()))?;
    let loopback = host_is_loopback(&host);
    match url.scheme() {
        "https" => {}
        "http" if loopback => {}
        "http" => {
            return Err(AiError::InvalidConfig(
                "HTTPS is required for non-loopback hosts".to_owned(),
            ));
        }
        _ => {
            return Err(AiError::InvalidConfig(
                "base URL must use HTTPS (or HTTP on loopback)".to_owned(),
            ));
        }
    }
    let mut normalized = url.to_string();
    while normalized.ends_with('/') {
        normalized.pop();
    }
    Ok(normalized)
}

/// Whether a host is loopback.
pub fn host_is_loopback(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            domain == "localhost" || domain.ends_with(".localhost")
        }
        Host::Ipv4(address) => address.is_loopback(),
        Host::Ipv6(address) => address.is_loopback(),
    }
}

/// Fingerprint binding a stored secret to its normalized base URL.
pub fn base_url_fingerprint(raw: &str) -> AiResult<String> {
    let normalized = normalize_base_url(raw)?;
    let digest = Sha256::digest(normalized.as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(hex[..32].to_owned())
}

fn validate_extra_header(header: &HeaderPair) -> AiResult<()> {
    let name = header.name.trim();
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(AiError::InvalidConfig(format!(
            "extra header name {:?} is invalid",
            header.name
        )));
    }
    if header
        .value
        .chars()
        .any(|ch| ch == '\r' || ch == '\n' || ch.is_control())
    {
        return Err(AiError::InvalidConfig(format!(
            "extra header {:?} contains control characters",
            header.name
        )));
    }
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "host"
            | "content-length"
            | "connection"
            | "transfer-encoding"
            | "proxy-authorization"
            | "cookie"
            | "authorization"
            | "x-api-key"
            | "x-goog-api-key"
    ) {
        return Err(AiError::InvalidConfig(format!(
            "extra header {:?} is reserved for credentials or transport",
            header.name
        )));
    }
    Ok(())
}

fn validate_env_name(name: &str) -> AiResult<()> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(AiError::InvalidConfig(format!(
            "environment variable name {name:?} is invalid"
        )));
    }
    Ok(())
}

fn validate_search(search: &SearchConfig) -> AiResult<()> {
    if !(1..=20).contains(&search.max_results) {
        return Err(AiError::InvalidConfig(
            "search max_results must be 1..=20".to_owned(),
        ));
    }
    if !search.endpoint.trim().is_empty() {
        normalize_base_url(&search.endpoint)?;
    } else if !matches!(search.engine, SearchEngine::Custom) {
        return Err(AiError::InvalidConfig(
            "search endpoint must not be empty".to_owned(),
        ));
    }
    Ok(())
}

fn validate_mcp(config: &AiConfig) -> AiResult<()> {
    let limits = &config.mcp_limits;
    if !(1..=32).contains(&limits.max_tool_rounds) {
        return Err(AiError::InvalidConfig(
            "MCP max_tool_rounds must be 1..=32".to_owned(),
        ));
    }
    if !(1024..=4 * 1024 * 1024).contains(&limits.max_tool_result_bytes) {
        return Err(AiError::InvalidConfig(
            "MCP max_tool_result_bytes must be 1024..=4194304".to_owned(),
        ));
    }
    if !(1..=32).contains(&limits.max_tool_calls_per_round) {
        return Err(AiError::InvalidConfig(
            "MCP max_tool_calls_per_round must be 1..=32".to_owned(),
        ));
    }
    if !(1..=120).contains(&limits.start_timeout_secs) {
        return Err(AiError::InvalidConfig(
            "MCP start timeout must be 1..=120 seconds".to_owned(),
        ));
    }
    if !(1..=60).contains(&limits.stop_timeout_secs) {
        return Err(AiError::InvalidConfig(
            "MCP stop timeout must be 1..=60 seconds".to_owned(),
        ));
    }
    if config.mcp_servers.len() > MAX_MCP_SERVERS {
        return Err(AiError::InvalidConfig(
            "too many MCP servers configured".to_owned(),
        ));
    }
    let mut ids = Vec::new();
    let mut handles = Vec::new();
    for server in &config.mcp_servers {
        validate_mcp_server(server)?;
        if ids.contains(&server.id) {
            return Err(AiError::InvalidConfig(format!(
                "duplicate MCP server id {:?}",
                server.id
            )));
        }
        if handles.contains(&server.handle) {
            return Err(AiError::InvalidConfig(format!(
                "duplicate MCP server handle {:?}",
                server.handle
            )));
        }
        ids.push(server.id.clone());
        handles.push(server.handle.clone());
    }
    Ok(())
}

/// Validate one MCP server entry.
pub fn validate_mcp_server(server: &McpServerConfig) -> AiResult<()> {
    if !is_slug(&server.id, 48) {
        return Err(AiError::InvalidConfig(format!(
            "MCP server id {:?} is invalid",
            server.id
        )));
    }
    if server.handle.is_empty()
        || server.handle.len() > 32
        || !server.handle.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
        || !server.handle.as_bytes()[0].is_ascii_alphanumeric()
    {
        return Err(AiError::InvalidConfig(format!(
            "MCP handle {:?} must be 1-32 lowercase letters, digits, '-' or '_'",
            server.handle
        )));
    }
    if server.name.trim().is_empty() || server.name.chars().count() > 80 {
        return Err(AiError::InvalidConfig(format!(
            "MCP server {:?} needs a name of at most 80 characters",
            server.id
        )));
    }
    if !(1..=300).contains(&server.timeout_secs) {
        return Err(AiError::InvalidConfig(format!(
            "MCP server {:?} timeout must be 1..=300 seconds",
            server.id
        )));
    }
    if !(1..=120).contains(&server.start_timeout_secs) {
        return Err(AiError::InvalidConfig(format!(
            "MCP server {:?} start timeout must be 1..=120 seconds",
            server.id
        )));
    }
    match &server.transport {
        McpTransport::Http { url } => {
            normalize_base_url(url).map_err(|error| {
                AiError::InvalidConfig(format!("MCP server {:?}: {error}", server.id))
            })?;
        }
        McpTransport::Command { command, args, env } => {
            if command.trim().is_empty() || command.chars().any(char::is_control) {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} needs a command",
                    server.id
                )));
            }
            if args.iter().any(|arg| arg.chars().any(char::is_control)) {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} has an argument with control characters",
                    server.id
                )));
            }
            if args.len() > 64 {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} has too many arguments",
                    server.id
                )));
            }
            for (name, value) in env {
                validate_env_name(name)?;
                if value.chars().any(char::is_control) {
                    return Err(AiError::InvalidConfig(format!(
                        "MCP server {:?} environment variable {name:?} has control characters",
                        server.id
                    )));
                }
            }
        }
    }
    match &server.auth {
        McpAuthConfig::None => {}
        McpAuthConfig::Header { name, secret_alias } => {
            if name.trim().is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} has an invalid auth header name",
                    server.id
                )));
            }
            if let Some(alias) = secret_alias
                && !is_slug(alias, 128)
            {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} secret alias is invalid",
                    server.id
                )));
            }
            if !matches!(server.transport, McpTransport::Http { .. }) {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?}: header auth requires HTTP transport",
                    server.id
                )));
            }
        }
        McpAuthConfig::OAuth {
            auth_url,
            token_url,
            client_id,
            redirect_port,
            ..
        } => {
            if !matches!(server.transport, McpTransport::Http { .. }) {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?}: OAuth requires HTTP transport",
                    server.id
                )));
            }
            normalize_base_url(auth_url)?;
            normalize_base_url(token_url)?;
            if client_id.trim().is_empty() || client_id.chars().any(char::is_control) {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} OAuth client id is invalid",
                    server.id
                )));
            }
            if *redirect_port < 1024 {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} OAuth loopback callback port must be 1024..=65535",
                    server.id
                )));
            }
        }
    }
    Ok(())
}

/// Whether `value` is a safe lowercase slug.
pub fn is_slug(value: &str, max_len: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_len
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
        && value.as_bytes()[0].is_ascii_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_off_and_requires_no_history() {
        let config = AiConfig::default();
        assert!(!config.enabled);
        assert!(!config.web_search);
        assert!(!config.mcp_enabled);
        assert!(!config.quick_actions.enabled);
        assert!(!config.reopen_recent.window_secs().is_some());
        validate_config(&config).unwrap();
    }

    #[test]
    fn https_is_enforced_except_for_loopback() {
        assert!(normalize_base_url("http://example.com/v1").is_err());
        assert!(normalize_base_url("http://127.0.0.1:11434/v1").is_ok());
        assert!(normalize_base_url("http://localhost:8080/v1").is_ok());
        assert!(normalize_base_url("http://[::1]:8080/v1").is_ok());
        assert!(normalize_base_url("ftp://example.com/v1").is_err());
        assert!(normalize_base_url("https://user:pass@example.com/v1").is_err());
        assert!(normalize_base_url("https://example.com/v1?x=1").is_err());
    }

    #[test]
    fn key_fingerprint_tracks_normalized_base_url() {
        let a = base_url_fingerprint("https://api.example.com/v1/").unwrap();
        let b = base_url_fingerprint("https://api.example.com/v1").unwrap();
        let c = base_url_fingerprint("https://api.example.com/v2").unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn reserved_extra_headers_are_rejected() {
        let mut provider = ProviderConfig::preset(ProviderKind::OpenAi);
        provider.extra_headers.push(HeaderPair {
            name: "Authorization".to_owned(),
            value: "Bearer nope".to_owned(),
        });
        assert!(validate_provider(&provider).is_err());
        provider.extra_headers[0].name = "X-Custom".to_owned();
        assert!(validate_provider(&provider).is_ok());
        provider.extra_headers[0].value = "bad\r\nvalue".to_owned();
        assert!(validate_provider(&provider).is_err());
    }

    #[test]
    fn missing_key_is_loopback_only() {
        let mut provider = ProviderConfig::preset(ProviderKind::OpenAi);
        provider.allow_missing_key = true;
        assert!(validate_provider(&provider).is_err());
        let ollama = ProviderConfig::preset(ProviderKind::Ollama);
        assert!(validate_provider(&ollama).is_ok());
    }

    #[test]
    fn system_prompt_respects_switches() {
        let mut config = AiConfig::default();
        assert!(config.system_prompt().is_none());
        config.custom_instructions = "Be concise.".to_owned();
        config.include_location_note = true;
        config.location_note = "Berlin".to_owned();
        let prompt = config.system_prompt().unwrap();
        assert!(prompt.contains("Be concise."));
        assert!(prompt.contains("Berlin"));
        config.system_prompt_enabled = false;
        assert!(config.system_prompt().is_none());
    }

    #[test]
    fn tools_are_offered_only_to_tool_capable_models() {
        let cursor = ProviderConfig::cli_preset(CliFlavor::Cursor);
        let model = &cursor.models[0];
        assert!(!cursor.capabilities_for(model).tools);
        let codex = ProviderConfig::cli_preset(CliFlavor::Codex);
        assert!(codex.capabilities_for(&codex.models[0]).tools);
        let ollama = ProviderConfig::preset(ProviderKind::Ollama);
        assert!(!ollama.capabilities_for(&ollama.models[0]).tools);
        let openai = ProviderConfig::preset(ProviderKind::OpenAi);
        assert!(openai.capabilities_for(&openai.models[0]).tools);
    }

    #[test]
    fn validation_rejects_bad_mcp_entries() {
        let mut config = AiConfig::default();
        config.mcp_servers.push(McpServerConfig {
            id: "bad".to_owned(),
            handle: "Bad Handle".to_owned(),
            name: "Bad".to_owned(),
            enabled: true,
            transport: McpTransport::Http {
                url: "http://example.com/mcp".to_owned(),
            },
            auth: McpAuthConfig::None,
            timeout_secs: 30,
            start_timeout_secs: 30,
        });
        assert!(validate_config(&config).is_err());
        config.mcp_servers[0].handle = "good".to_owned();
        config.mcp_servers[0].transport = McpTransport::Http {
            url: "https://example.com/mcp".to_owned(),
        };
        assert!(validate_config(&config).is_ok());
    }

    #[test]
    fn available_models_respects_switches() {
        let mut config = AiConfig::default();
        assert!(config.available_models().is_empty());
        config.providers[0].enabled = true;
        assert!(!config.available_models().is_empty());
        config.default_model = Some(ModelRef::new("openai", "gpt-4.1"));
        let (provider, model) = config.effective_default_model().unwrap();
        assert_eq!(provider.id, "openai");
        assert_eq!(model.id, "gpt-4.1");
    }
}
