#![allow(clippy::collapsible_if, clippy::needless_return)]
//! AI subsystem integration for the Rune shell.
//!
//! State, worker threads and event polling for Quick AI (palette), the AI Chat
//! window, Quick Actions (selection transform + preview panel), MCP lifecycle
//! and OAuth. Rendering lives in `views::ai`; Settings panes in
//! `views::settings`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ansa_ai::AiError;
use ansa_ai::attachments::{self, AttachmentInput, PreparedAttachment};
use ansa_ai::chat::{
    Chat, Message, Role, SourceCitation, TokenUsage, ToolCallRecord, ToolCallStatus, chat_to_reopen,
};
use ansa_ai::cli::{self, CliReadiness};
use ansa_ai::config::{
    AiConfig, McpAuthConfig, McpServerConfig, McpTransport, McpTrust, ModelConfig, ModelRef,
    ProviderConfig, ProviderKind, QuickActionOutput, ReasoningEffort, ReopenRecent,
    RetentionPreset, SearchEngine, TranslateEngine,
};
use ansa_ai::markdown::split_suggestions;
use ansa_ai::mcp::{self, McpTool};
use ansa_ai::provider::{
    self, CompletionResult, HttpTransport, ProviderMessage, ProviderRequest, ReqwestTransport,
    StreamEvent,
};
use ansa_ai::quick_actions::{
    self, CaptureMethod, QuickActionPanel, QuickActionRun, SelectionOutcome as CaptureOutcome,
};
use ansa_ai::search::{self, SearchTrace};
use ansa_ai::store::{AiStore, now_ms};
use ansa_clipboard::InsertionTarget;
use ansa_domain::{Command, CommandId, CommandKind};
use ansa_platform_api::hotkey::{HotkeyBinding, HotkeyRegistration};
use rune::{AppHandle, TextEdit, Tx};

use crate::Launcher;

pub(crate) const AI_ASK_COMMAND_ID: &str = "ansa:ai";
pub(crate) const AI_CHAT_COMMAND_ID: &str = "ansa:ai-chat";
pub(crate) const QUICK_ACTION_PREFIX: &str = "ansa:quick-action:";
pub(crate) use ansa_ai::store::new_chat_id;

fn key_char(key: &rune::Key) -> Option<char> {
    match key {
        rune::Key::Text(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => Some(ch),
                _ => None,
            }
        }
        rune::Key::Command(ch) => Some(*ch),
        _ => None,
    }
}

/// Streaming UI channel shared by Quick AI and the AI Chat window.
#[derive(Default)]
pub(crate) struct ConvoStream {
    pub(crate) streaming: bool,
    pub(crate) rx: Option<Receiver<WorkerEvent>>,
    pub(crate) cancel: Option<Arc<AtomicBool>>,
    pub(crate) search_trace: Option<SearchTrace>,
    pub(crate) pending_tools: Vec<ToolCallRecord>,
    pub(crate) status: Option<String>,
}

impl ConvoStream {
    pub(crate) fn cancel(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::SeqCst);
        }
        self.rx = None;
        self.streaming = false;
    }
}

/// Events emitted by a completion worker.
pub(crate) enum WorkerEvent {
    Text(String),
    Reasoning(String),
    Search(SearchTrace),
    Tool(ToolCallRecord),
    Done {
        result: CompletionResult,
        sources: Vec<SourceCitation>,
        tool_calls: Vec<ToolCallRecord>,
    },
    Error(String),
    Cancelled,
}

/// Quick AI menu overlays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuickMenu {
    Actions,
    Model,
    Reasoning,
    Plus,
}

/// One row in a Quick AI menu overlay.
pub(crate) struct QuickMenuRow {
    pub(crate) label: String,
    pub(crate) hint: String,
    pub(crate) enabled: bool,
    pub(crate) selected: bool,
}

/// State of the palette Quick AI surface.
pub(crate) struct QuickAiState {
    pub(crate) open: bool,
    pub(crate) chat: Chat,
    pub(crate) stream: ConvoStream,
    pub(crate) error: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) menu: Option<QuickMenu>,
    pub(crate) menu_index: usize,
    pub(crate) attachments: Vec<AttachmentInput>,
    pub(crate) suggestions: Vec<String>,
    pub(crate) suggestion_index: usize,
    pub(crate) reasoning: ReasoningEffort,
    pub(crate) models: Vec<ModelRef>,
    pub(crate) models_loaded: bool,
    pub(crate) last_assistant_id: Option<String>,
}

impl Default for QuickAiState {
    fn default() -> Self {
        Self {
            open: false,
            chat: Chat::new("draft", now_ms()),
            stream: ConvoStream::default(),
            error: None,
            notice: None,
            menu: None,
            menu_index: 0,
            attachments: Vec::new(),
            suggestions: Vec::new(),
            suggestion_index: 0,
            reasoning: ReasoningEffort::Auto,
            models: Vec::new(),
            models_loaded: false,
            last_assistant_id: None,
        }
    }
}

/// AI Chat window state.
pub(crate) struct ChatWindowState {
    pub(crate) open: bool,
    pub(crate) chats: Vec<Chat>,
    pub(crate) selected: Option<String>,
    pub(crate) draft: TextEdit,
    pub(crate) stream: ConvoStream,
    pub(crate) error: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) menu: Option<QuickMenu>,
    pub(crate) menu_index: usize,
    pub(crate) rename: Option<TextEdit>,
    pub(crate) rename_revealed: bool,
    pub(crate) reasoning: ReasoningEffort,
    pub(crate) suggestions: Vec<String>,
    pub(crate) last_closed_ms: Option<u64>,
    pub(crate) loaded: bool,
}

impl Default for ChatWindowState {
    fn default() -> Self {
        Self {
            open: false,
            chats: Vec::new(),
            selected: None,
            draft: TextEdit::new(""),
            stream: ConvoStream::default(),
            error: None,
            notice: None,
            menu: None,
            menu_index: 0,
            rename: None,
            rename_revealed: false,
            reasoning: ReasoningEffort::Auto,
            suggestions: Vec::new(),
            last_closed_ms: None,
            loaded: false,
        }
    }
}

/// Preview panel state for Quick Actions.
pub(crate) struct QuickPanelState {
    pub(crate) panel: QuickActionPanel,
    pub(crate) target: Option<InsertionTarget>,
}

/// Events from a Quick Action worker.
pub(crate) enum QaEvent {
    Selection(String),
    Delta(String),
    Done { content: String, usage: TokenUsage },
    Error(String),
    Cancelled,
}

/// Events from MCP lifecycle workers.
pub(crate) enum McpUiEvent {
    Tested {
        server_id: String,
        tools: Vec<McpTool>,
        error: Option<String>,
    },
    Started {
        server_id: String,
        tools: Vec<McpTool>,
        error: Option<String>,
    },
    OAuth {
        server_id: String,
        error: Option<String>,
    },
}

/// Events from model-listing workers.
pub(crate) enum ListModelsEvent {
    Done {
        provider_id: String,
        result: Result<Vec<String>, String>,
    },
}

/// AI subsystem state attached to the Launcher.
pub(crate) struct AiState {
    pub(crate) config: AiConfig,
    pub(crate) store: Option<AiStore>,
    pub(crate) error: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) loaded: bool,
    pub(crate) fields: BTreeMap<String, TextEdit>,
    pub(crate) reveal_prompt: bool,
    pub(crate) editing: bool,
    pub(crate) quick: QuickAiState,
    pub(crate) chat: ChatWindowState,
    pub(crate) chat_window: Option<rune::WindowHandle>,
    pub(crate) qa_panel: Option<QuickPanelState>,
    pub(crate) qa_rx: Option<Receiver<QaEvent>>,
    pub(crate) qa_cancel: Option<Arc<AtomicBool>>,
    pub(crate) qa_window: Option<rune::WindowHandle>,
    pub(crate) qa_queue: Arc<Mutex<Vec<String>>>,
    pub(crate) qa_registrations: Vec<HotkeyRegistration>,
    pub(crate) qa_shortcut_errors: Vec<String>,
    pub(crate) mcp_rx: Option<Receiver<McpUiEvent>>,
    pub(crate) mcp_tools: BTreeMap<String, Vec<McpTool>>,
    pub(crate) mcp_status: BTreeMap<String, String>,
    pub(crate) list_rx: Option<Receiver<ListModelsEvent>>,
    pub(crate) list_pending: Option<String>,
    pub(crate) cli_readiness: BTreeMap<String, CliReadiness>,
    pub(crate) settings_notice: Option<String>,
    pub(crate) settings_error: Option<String>,
    pub(crate) oauth_pending: Option<String>,
}

impl Default for AiState {
    fn default() -> Self {
        Self {
            config: AiConfig::default(),
            store: None,
            error: None,
            notice: None,
            loaded: false,
            fields: BTreeMap::new(),
            reveal_prompt: false,
            editing: false,
            quick: QuickAiState::default(),
            chat: ChatWindowState::default(),
            chat_window: None,
            qa_panel: None,
            qa_rx: None,
            qa_cancel: None,
            qa_window: None,
            qa_queue: Arc::new(Mutex::new(Vec::new())),
            qa_registrations: Vec::new(),
            qa_shortcut_errors: Vec::new(),
            mcp_rx: None,
            mcp_tools: BTreeMap::new(),
            mcp_status: BTreeMap::new(),
            list_rx: None,
            list_pending: None,
            cli_readiness: BTreeMap::new(),
            settings_notice: None,
            settings_error: None,
            oauth_pending: None,
        }
    }
}

impl AiState {
    pub(crate) fn ensure_field(&mut self, key: &str, initial: &str) {
        self.fields
            .entry(key.to_owned())
            .or_insert_with(|| TextEdit::new(initial));
    }

    pub(crate) fn ensure_secret_field(&mut self, key: &str) {
        self.fields
            .entry(key.to_owned())
            .or_insert_with(|| TextEdit::new("").secure());
    }

    pub(crate) fn set_field(&mut self, key: &str, value: &str) {
        let edit = self
            .fields
            .entry(key.to_owned())
            .or_insert_with(|| TextEdit::new(value));
        edit.replace_text(value);
    }

    pub(crate) fn field_text(&self, key: &str) -> &str {
        self.fields.get(key).map_or("", |edit| edit.text.as_str())
    }
}

/// Load AI state at startup (lazily creates nothing while off).
impl Launcher {
    /// Trimmed text of a prepared AI settings field.
    pub(crate) fn ai_field_clone(&self, key: &str) -> String {
        self.ai.field_text(key).trim().to_owned()
    }

    /// Display labels for the cached available model references.
    pub(crate) fn ai_quick_model_labels(&self) -> Vec<String> {
        self.ai
            .quick
            .models
            .iter()
            .map(|reference| {
                self.ai
                    .config
                    .resolve_model(reference)
                    .map(|(provider, model)| format!("{} · {}", provider.name, model.label))
                    .unwrap_or_else(|| {
                        format!("{} / {}", reference.provider_id, reference.model_id)
                    })
            })
            .collect()
    }

    pub(crate) fn ai_load(&mut self) {
        if self.ai.loaded {
            return;
        }
        self.ai.loaded = true;
        match AiStore::open(&self.data_dir) {
            Ok(store) => {
                let config = match store.load_config() {
                    Ok(config) => config,
                    Err(error) => {
                        self.ai.error = Some(error.to_string());
                        AiConfig::default()
                    }
                };
                self.ai.config = config;
                self.ai.store = Some(store);
            }
            Err(error) => {
                self.ai.store = None;
                self.ai.error = Some(format!(
                    "AI vault unavailable: {error}. Secrets require the OS keychain/vault."
                ));
                // Config default remains off; loading config still works from file if vault unlockable later.
            }
        }
        self.ai_config_apply();
    }

    /// Apply config side effects after load/change (commands, shortcuts, CLI probes).
    pub(crate) fn ai_config_apply(&mut self) {
        self.ai.quick.reasoning = self.ai.config.reasoning_effort;
        self.refresh_ai_commands();
        self.ai_sync_shortcuts();
        self.ai_refresh_cli();
        self.ai_prepare_fields();
        if !self.ai.config.enabled {
            if self.ai.quick.stream.streaming {
                self.ai.quick.stream.cancel();
            }
            if self.ai.chat.stream.streaming {
                self.ai.chat.stream.cancel();
            }
            self.ai.quick.open = false;
            self.ai.quick.menu = None;
        }
    }

    /// Recompute cached CLI readiness.
    pub(crate) fn ai_refresh_cli(&mut self) {
        self.ai.cli_readiness.clear();
        if !self.ai.config.enabled {
            return;
        }
        for provider in &self.ai.config.providers {
            if provider.kind == ProviderKind::Cli {
                self.ai
                    .cli_readiness
                    .insert(provider.id.clone(), cli::detect(provider));
            }
        }
    }

    /// Pre-create settings text fields so the read-only render pass can reference them.
    pub(crate) fn ai_prepare_fields(&mut self) {
        self.ai.ensure_field(
            "ai.custom_instructions",
            &self.ai.config.custom_instructions.clone(),
        );
        self.ai
            .ensure_field("ai.location_note", &self.ai.config.location_note.clone());
        self.ai.ensure_secret_field("ai.search_key");
        let search_endpoint = self.ai.config.search.endpoint.clone();
        self.ai.ensure_field("ai.search_endpoint", &search_endpoint);
        for provider in self.ai.config.providers.clone() {
            let base_key = format!("provider:{}:base_url", provider.id);
            let name_key = format!("provider:{}:name", provider.id);
            let key_key = format!("provider:{}:key", provider.id);
            let model_key = format!("provider:{}:model_new", provider.id);
            let cli_key = format!("provider:{}:cli_command", provider.id);
            let env_key = format!("provider:{}:cli_env", provider.id);
            let headers_key = format!("provider:{}:headers", provider.id);
            let base = provider.base_url.clone();
            let name = provider.name.clone();
            let cli_cmd = provider
                .cli
                .as_ref()
                .and_then(|cli| cli.command.clone())
                .unwrap_or_default();
            let env_text = provider
                .cli
                .as_ref()
                .map(|cli| {
                    cli.env
                        .iter()
                        .map(|(key, value)| format!("{key}={value}"))
                        .collect::<Vec<_>>()
                        .join(";")
                })
                .unwrap_or_default();
            let headers_text = provider
                .extra_headers
                .iter()
                .map(|header| format!("{}: {}", header.name, header.value))
                .collect::<Vec<_>>()
                .join(";");
            self.ai.ensure_field(&base_key, &base);
            self.ai.ensure_field(&name_key, &name);
            self.ai.ensure_secret_field(&key_key);
            self.ai.ensure_field(&model_key, "");
            self.ai.ensure_field(&cli_key, &cli_cmd);
            self.ai.ensure_field(&env_key, &env_text);
            self.ai.ensure_field(&headers_key, &headers_text);
        }
        for server in self.ai.config.mcp_servers.clone() {
            self.ai_prepare_mcp_fields(&server);
        }
        // New-server form defaults.
        for (key, value) in [
            ("mcp:new:name", ""),
            ("mcp:new:handle", ""),
            ("mcp:new:url", ""),
            ("mcp:new:command", ""),
            ("mcp:new:args", ""),
            ("mcp:new:env", ""),
            ("mcp:new:oauth_auth", ""),
            ("mcp:new:oauth_token", ""),
            ("mcp:new:client_id", ""),
            ("mcp:new:turn", ""),
        ] {
            self.ai.ensure_field(key, value);
        }
        self.ai.ensure_secret_field("mcp:new:secret");
        let translate_target = self.ai.config.quick_actions.translate_target.clone();
        self.ai
            .ensure_field("qa.translate_target", &translate_target);
        for action in self.ai.config.quick_actions.actions.clone() {
            let name_key = format!("qa:{}:name", action.id);
            let prompt_key = format!("qa:{}:prompt", action.id);
            let shortcut_key = format!("qa:{}:shortcut", action.id);
            let icon_key = format!("qa:{}:icon", action.id);
            let name = action.name.clone();
            let prompt = action.prompt.clone();
            let shortcut = action.shortcut.clone().unwrap_or_default();
            self.ai.ensure_field(&name_key, &name);
            self.ai.ensure_field(&prompt_key, &prompt);
            self.ai.ensure_field(&shortcut_key, &shortcut);
            let icon = action.icon.clone();
            self.ai.ensure_field(&icon_key, &icon);
        }
        self.ai.ensure_field("qa:new:name", "");
        self.ai.ensure_field("qa:new:prompt", "");
        self.ai.ensure_field("qa:new:icon", "edit");
    }

    fn ai_prepare_mcp_fields(&mut self, server: &McpServerConfig) {
        let name_key = format!("mcp:{}:name", server.id);
        let handle_key = format!("mcp:{}:handle", server.id);
        let url_key = format!("mcp:{}:url", server.id);
        let command_key = format!("mcp:{}:command", server.id);
        let args_key = format!("mcp:{}:args", server.id);
        let env_key = format!("mcp:{}:env", server.id);
        let oauth_auth = match &server.auth {
            McpAuthConfig::OAuth { auth_url, .. } => auth_url.clone(),
            _ => String::new(),
        };
        let oauth_token = match &server.auth {
            McpAuthConfig::OAuth { token_url, .. } => token_url.clone(),
            _ => String::new(),
        };
        let client_id = match &server.auth {
            McpAuthConfig::OAuth { client_id, .. } => client_id.clone(),
            _ => String::new(),
        };
        let (url, command, args, env) = match &server.transport {
            McpTransport::Http { url } => {
                (url.clone(), String::new(), String::new(), String::new())
            }
            McpTransport::Command { command, args, env } => (
                String::new(),
                command.clone(),
                args.join(" "),
                env.iter()
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect::<Vec<_>>()
                    .join(";"),
            ),
        };
        self.ai.ensure_field(&name_key, &server.name);
        self.ai.ensure_field(&handle_key, &server.handle);
        self.ai.ensure_field(&url_key, &url);
        self.ai.ensure_field(&command_key, &command);
        self.ai.ensure_field(&args_key, &args);
        self.ai.ensure_field(&env_key, &env);
        self.ai
            .ensure_field(&format!("mcp:{}:oauth_auth", server.id), &oauth_auth);
        self.ai
            .ensure_field(&format!("mcp:{}:oauth_token", server.id), &oauth_token);
        self.ai
            .ensure_field(&format!("mcp:{}:client_id", server.id), &client_id);
        self.ai
            .ensure_secret_field(&format!("mcp:{}:secret", server.id));
    }

    pub(crate) fn ai_store_save(&mut self) -> bool {
        let Some(store) = self.ai.store.as_ref() else {
            self.ai.settings_error = Some(
                "Vault is unavailable; AI settings can be previewed but not saved.".to_owned(),
            );
            return false;
        };
        match store.save_config(&self.ai.config) {
            Ok(()) => {
                self.ai.error = None;
                self.ai.settings_error = None;
                true
            }
            Err(error) => {
                self.ai.settings_error = Some(error.to_string());
                false
            }
        }
    }

    /// Persist config and apply side effects.
    pub(crate) fn ai_commit(&mut self) -> bool {
        if !self.ai_store_save() {
            return false;
        }
        self.ai_config_apply();
        true
    }

    // --- Catalog commands ---------------------------------------------------

    pub(crate) fn ai_commands(&self) -> Vec<Command> {
        if !self.ai.config.enabled {
            return Vec::new();
        }
        let mut commands = Vec::new();
        let mut ask = Command::new(
            CommandId::new(AI_ASK_COMMAND_ID).expect("static AI command"),
            "Ask AI",
            CommandKind::Feature {
                namespace: "ai".to_owned(),
            },
        )
        .with_subtitle("Quick AI in the palette · streaming replies")
        .with_keywords(["ai", "ask", "chat", "assistant", "gpt", "claude"]);
        ask.alias = Some("ai".to_owned());
        commands.push(ask);
        commands.push(
            Command::new(
                CommandId::new(AI_CHAT_COMMAND_ID).expect("static AI command"),
                "AI Chat",
                CommandKind::Feature {
                    namespace: "ai".to_owned(),
                },
            )
            .with_subtitle("Chat history window")
            .with_keywords(["ai", "chat", "history", "conversation"]),
        );
        if self.ai.config.quick_actions.enabled {
            for action in &self.ai.config.quick_actions.actions {
                if !action.enabled {
                    continue;
                }
                let id = format!("{QUICK_ACTION_PREFIX}{}", action.id);
                let Ok(command_id) = CommandId::new(&id) else {
                    continue;
                };
                let output = match action.output {
                    QuickActionOutput::Replace => "Replace selection",
                    QuickActionOutput::Preview => "Preview result",
                    QuickActionOutput::Panel => "Summarize in panel",
                };
                commands.push(
                    Command::new(
                        command_id,
                        &action.name,
                        CommandKind::Feature {
                            namespace: "quick-action".to_owned(),
                        },
                    )
                    .with_subtitle(format!("Quick Action · {output}"))
                    .with_keywords(["ai", "quick", "action", "transform"]),
                );
            }
        }
        commands
    }

    /// "Use … with …" fallback rows appended to search results while AI is on.
    pub(crate) fn ai_fallback_commands(&self, query: &str) -> Vec<Command> {
        if !self.ai.config.enabled {
            return Vec::new();
        }
        let query_trimmed = query.trim();
        if query_trimmed.is_empty() {
            return Vec::new();
        }
        let excerpt: String = query_trimmed.chars().take(40).collect();
        let mut commands = Vec::new();
        for (provider, model) in self.ai.config.available_models().into_iter().take(4) {
            let Some(index) = provider
                .models
                .iter()
                .position(|entry| entry.id == model.id)
            else {
                continue;
            };
            let id = format!("ansa:ai-use:{}:{}", provider.id, index);
            let Ok(command_id) = CommandId::new(&id) else {
                continue;
            };
            commands.push(
                Command::new(
                    command_id,
                    format!("Use “{}” with {}", excerpt, model.label),
                    CommandKind::Feature {
                        namespace: "ai".to_owned(),
                    },
                )
                .with_subtitle(format!("Ask AI using {} · {}", provider.name, model.label))
                .with_keywords([
                    "ai",
                    "use",
                    "with",
                    "ask",
                    "model",
                    &provider.name,
                    &model.id,
                ]),
            );
        }
        commands
    }

    /// Execute a "Use … with …" fallback row: open Quick AI with that model
    /// and send the current query.
    pub(crate) fn ai_execute_fallback(&mut self, rest: &str, tx: &mut Tx) {
        let Some((provider_id, index)) = rest.rsplit_once(':') else {
            return;
        };
        let Ok(index) = index.parse::<usize>() else {
            return;
        };
        let Some(provider) = self.ai.config.provider(provider_id) else {
            return;
        };
        let Some(model) = provider.models.get(index) else {
            return;
        };
        if !provider.enabled || !model.enabled {
            self.ai.notice = Some("That model is disabled in Settings → AI".to_owned());
            return;
        }
        let query = self.query.text.trim().to_owned();
        self.ai.quick.chat.model = Some(ModelRef::new(&provider.id, &model.id));
        self.open_quick_ai(&query, tx);
        if !query.is_empty() {
            self.ai_send_quick(tx);
        }
    }

    /// Splice the current AI commands into the engine catalog.
    pub(crate) fn refresh_ai_commands(&mut self) {
        let mut commands: Vec<Command> = self
            .engine
            .catalog()
            .iter()
            .filter(|command| {
                let id = command.id.as_str();
                id != AI_ASK_COMMAND_ID
                    && id != AI_CHAT_COMMAND_ID
                    && !id.starts_with(QUICK_ACTION_PREFIX)
            })
            .cloned()
            .collect();
        commands.extend(self.ai_commands());
        self.engine.replace_catalog(commands.clone());
        self.registry
            .register_provider(ansa_alpha::CatalogSearchProvider::new(commands));
        self.refresh_home();
        if !self.engine.query().trim().is_empty() {
            self.resync_search();
        }
    }

    // --- Quick Actions shortcuts -------------------------------------------

    pub(crate) fn ai_sync_shortcuts(&mut self) {
        self.ai.qa_registrations.clear();
        self.ai.qa_shortcut_errors.clear();
        if !(self.ai.config.enabled && self.ai.config.quick_actions.enabled) {
            return;
        }
        let handle = self.handle.clone();
        for action in &self.ai.config.quick_actions.actions {
            if !action.enabled {
                continue;
            }
            let Some(shortcut) = action
                .shortcut
                .as_ref()
                .filter(|value| !value.trim().is_empty())
            else {
                continue;
            };
            let Ok(binding) = HotkeyBinding::parse(shortcut) else {
                self.ai
                    .qa_shortcut_errors
                    .push(format!("{}: invalid shortcut {shortcut:?}", action.name));
                continue;
            };
            let reserved = [
                crate::hotkeys::ShortcutKind::Summon,
                crate::hotkeys::ShortcutKind::ClipboardHistory,
                crate::hotkeys::ShortcutKind::ClipboardSequential,
            ]
            .into_iter()
            .find(|kind| self.hotkeys.binding(*kind) == Some(binding));
            if let Some(kind) = reserved {
                self.ai.qa_shortcut_errors.push(format!(
                    "{}: {shortcut} is already assigned to {}",
                    action.name,
                    kind.label()
                ));
                continue;
            }
            let id = action.id.clone();
            let queue = self.ai.qa_queue.clone();
            let wake = handle.clone();
            let callback = move |_event: ansa_platform_api::hotkey::HotkeyEvent| {
                if let Ok(mut queue) = queue.lock() {
                    if queue.len() >= 8 {
                        queue.remove(0);
                    }
                    queue.push(id.clone());
                }
                wake.wake();
            };
            match HotkeyRegistration::register_saved(Some(&binding.canonical()), callback) {
                Ok((registration, warning)) => {
                    if let Some(warning) = warning {
                        self.ai
                            .qa_shortcut_errors
                            .push(format!("{}: {warning}", action.name));
                    }
                    self.ai.qa_registrations.push(registration);
                }
                Err(error) => {
                    self.ai.qa_shortcut_errors.push(format!(
                        "{}: shortcut {shortcut:?} unavailable ({error})",
                        action.name
                    ));
                }
            }
        }
    }

    // --- Quick AI (palette) -------------------------------------------------

    pub(crate) fn open_quick_ai(&mut self, initial: &str, tx: &mut Tx) {
        if !self.ai.config.enabled {
            self.ai.notice = Some("Enable AI in Settings → AI first".to_owned());
            return;
        }
        if self.local.mode.is_some() {
            self.leave_feature_mode();
        }
        self.local.form = None;
        self.panel = None;
        self.emoji_query = None;
        self.setup = None;
        self.detail = None;
        self.ai.quick.open = true;
        self.ai.quick.error = None;
        self.ai.quick.menu = None;
        self.ai.quick.models_loaded = false;
        if initial.trim().is_empty()
            && self.ai.quick.chat.is_empty()
            && self.ai.quick.chat.id == "draft"
        {
            self.ai.quick.chat = Chat::new(new_chat_id(), now_ms());
        }
        self.query = TextEdit::new(initial);
        self.query.focused = true;
        self.engine.set_query("");
        tx.focus("search", false);
        self.sync_window_height(tx);
    }

    pub(crate) fn close_quick_ai(&mut self, tx: &mut Tx) {
        self.ai_finalize_quick();
        self.ai.quick.stream.cancel();
        self.ai.quick.open = false;
        self.ai.quick.menu = None;
        self.ai.quick.attachments.clear();
        self.ai.quick.error = None;
        self.ai.quick.notice = None;
        self.query = TextEdit::new("");
        self.query.focused = true;
        self.engine.set_query("");
        tx.focus("search", false);
        self.sync_window_height(tx);
    }

    fn ai_finalize_quick(&mut self) {
        let chat = &mut self.ai.quick.chat;
        if chat.is_empty() {
            return;
        }
        chat.refresh_title();
        chat.updated_at = now_ms();
        let config = self.ai.config.clone();
        let chat_clone = chat.clone();
        if let Some(store) = self.ai.store.as_ref() {
            let _ = store.save_chat(&config, &chat_clone);
        }
    }

    /// Resolve the model for Quick AI / chat: chat model, else config default.
    pub(crate) fn ai_resolve_chat_model(
        &self,
        chat: &Chat,
    ) -> Option<(ProviderConfig, ModelConfig, ModelRef)> {
        if let Some(reference) = &chat.model
            && let Some((provider, model)) = self.ai.config.resolve_model(reference)
            && provider.enabled
            && model.enabled
        {
            return Some((provider.clone(), model.clone(), reference.clone()));
        }
        let (provider, model) = self.ai.config.effective_default_model()?;
        Some((
            provider.clone(),
            model.clone(),
            ModelRef::new(&provider.id, &model.id),
        ))
    }

    pub(crate) fn ai_available_models(&self) -> Vec<(ModelRef, String)> {
        self.ai
            .config
            .available_models()
            .into_iter()
            .map(|(provider, model)| {
                (
                    ModelRef::new(&provider.id, &model.id),
                    format!("{} · {}", provider.name, model.label),
                )
            })
            .collect()
    }

    /// Send the current palette query (or attachments) as a quick AI message.
    pub(crate) fn ai_send_quick(&mut self, tx: &mut Tx) {
        let _ = tx;
        if !self.ai.config.enabled {
            return;
        }
        if self.ai.quick.stream.streaming {
            self.ai.quick.notice = Some("Stop or wait for the current reply first".to_owned());
            return;
        }
        let text = self.query.text.trim().to_owned();
        if text.is_empty() && self.ai.quick.attachments.is_empty() {
            return;
        }
        let chat = &self.ai.quick.chat;
        let Some((provider, model, _model_ref)) = self.ai_resolve_chat_model(chat) else {
            self.ai.quick.error = Some(
                "No enabled AI model. Open Settings → AI and enable a provider and model."
                    .to_owned(),
            );
            return;
        };
        let caps = provider.capabilities_for(&model);
        let prepared =
            match attachments::prepare_attachments(&caps, self.ai.quick.attachments.clone()) {
                Ok(prepared) => prepared,
                Err(error) => {
                    self.ai.quick.error = Some(error.to_string());
                    return;
                }
            };
        let composed = attachments::compose_user_text(&text, &prepared);
        if self.ai.quick.chat.id == "draft" || self.ai.quick.chat.id.is_empty() {
            self.ai.quick.chat = Chat::new(new_chat_id(), now_ms());
        }
        let now = now_ms();
        let mut user = Message::user(
            format!("u{}", self.ai.quick.chat.messages.len()),
            composed,
            now,
        );
        user.attachments = prepared.iter().map(PreparedAttachment::meta).collect();
        self.ai.quick.chat.messages.push(user);
        self.ai.quick.chat.model = Some(ModelRef::new(&provider.id, &model.id));
        self.ai.quick.chat.updated_at = now;
        self.ai.quick.chat.refresh_title();
        self.query = TextEdit::new("");
        self.query.focused = true;
        self.ai.quick.attachments.clear();
        self.ai.quick.error = None;
        self.ai.quick.notice = None;
        self.ai.quick.suggestions.clear();
        self.ai.quick.menu = None;
        let reasoning = if self.ai.quick.reasoning == ReasoningEffort::Auto {
            self.ai.config.reasoning_effort
        } else {
            self.ai.quick.reasoning
        };
        self.ai_start_completion(provider, model, prepared, reasoning, true);
    }

    fn ai_start_completion(
        &mut self,
        provider: ProviderConfig,
        model: ModelConfig,
        prepared: Vec<PreparedAttachment>,
        reasoning: ReasoningEffort,
        quick: bool,
    ) {
        let Some(store) = self.ai.store.as_ref() else {
            let error = "Vault is unavailable; API keys cannot be resolved".to_owned();
            if quick {
                self.ai.quick.error = Some(error);
            } else {
                self.ai.chat.error = Some(error);
            }
            return;
        };
        let key = if provider.kind == ProviderKind::Cli {
            None
        } else {
            match store.provider_key(&provider) {
                Ok(key) => key,
                Err(error) => {
                    if quick {
                        self.ai.quick.error = Some(error.to_string());
                    } else {
                        self.ai.chat.error = Some(error.to_string());
                    }
                    return;
                }
            }
        };
        if provider.kind != ProviderKind::Cli
            && key.as_deref().unwrap_or("").is_empty()
            && !(provider.is_loopback())
        {
            let error = format!(
                "{} has no API key. Add one in Settings → AI.",
                provider.name
            );
            if quick {
                self.ai.quick.error = Some(error);
            } else {
                self.ai.chat.error = Some(error);
            }
            return;
        }
        let search_key = if self.ai.config.web_search && self.ai.config.search.engine.requires_key()
        {
            match store.search_key(&self.ai.config.search) {
                Ok(key) => key,
                Err(error) => {
                    if quick {
                        self.ai.quick.error = Some(error.to_string());
                    } else {
                        self.ai.chat.error = Some(error.to_string());
                    }
                    return;
                }
            }
        } else {
            None
        };
        let chat_for_worker = if quick {
            self.ai.quick.chat.clone()
        } else {
            self.ai
                .chat
                .selected
                .as_ref()
                .and_then(|id| self.ai.chat.chats.iter().find(|chat| &chat.id == id))
                .cloned()
                .unwrap_or_else(|| Chat::new("draft", now_ms()))
        };
        if !quick && chat_for_worker.id == "draft" {
            // Start a real chat in the chat window.
            let new_chat = Chat::new(new_chat_id(), now_ms());
            self.ai.chat.chats.push(new_chat.clone());
            self.ai.chat.selected = Some(new_chat.id.clone());
            self.ai.chat.draft = TextEdit::new("");
            let prepared_for_user = prepared.clone();
            return self.ai_chat_send_with_model(provider, model, prepared_for_user, reasoning);
        }
        // Assistant placeholder lives at the end of the chat.
        let assistant =
            Message::assistant(format!("a{}", chat_for_worker.messages.len()), now_ms());
        let assistant_id = assistant.id.clone();
        if quick {
            self.ai.quick.chat.messages.push(assistant);
            self.ai.quick.last_assistant_id = Some(assistant_id);
        } else if let Some(chat) = self
            .ai
            .chat
            .chats
            .iter_mut()
            .find(|chat| chat.id == chat_for_worker.id)
        {
            chat.messages.push(assistant);
        }
        let wake = self.handle.clone();
        let config = self.ai.config.clone();
        let data_dir = self.data_dir.clone();
        let (rx, cancel) = spawn_completion(CompletionJob {
            config,
            data_dir,
            provider,
            model,
            key,
            search_key,
            chat: chat_for_worker,
            prepared,
            reasoning,
            wake,
        });
        if quick {
            self.ai.quick.stream = ConvoStream {
                streaming: true,
                rx: Some(rx),
                cancel: Some(cancel),
                search_trace: None,
                pending_tools: Vec::new(),
                status: Some("Thinking…".to_owned()),
            };
            self.ai.quick.error = None;
        } else {
            self.ai.chat.stream = ConvoStream {
                streaming: true,
                rx: Some(rx),
                cancel: Some(cancel),
                search_trace: None,
                pending_tools: Vec::new(),
                status: Some("Thinking…".to_owned()),
            };
            self.ai.chat.error = None;
        }
    }

    pub(crate) fn ai_chat_send_with_model(
        &mut self,
        provider: ProviderConfig,
        model: ModelConfig,
        prepared: Vec<PreparedAttachment>,
        reasoning: ReasoningEffort,
    ) {
        let text = self.ai.chat.draft.text.trim().to_owned();
        if text.is_empty() && prepared.is_empty() {
            return;
        }
        let Some(selected_id) = self.ai.chat.selected.clone() else {
            let chat = Chat::new(new_chat_id(), now_ms());
            self.ai.chat.selected = Some(chat.id.clone());
            self.ai.chat.chats.push(chat);
            return self.ai_chat_send_with_model(provider, model, prepared, reasoning);
        };
        let composed = attachments::compose_user_text(&text, &prepared);
        let now = now_ms();
        let Some(chat) = self
            .ai
            .chat
            .chats
            .iter_mut()
            .find(|chat| chat.id == selected_id)
        else {
            return;
        };
        if !prepared.is_empty() {
            // Capability check happened before calling.
        }
        let mut user = Message::user(format!("u{}", chat.messages.len()), composed, now);
        user.attachments = prepared.iter().map(PreparedAttachment::meta).collect();
        chat.messages.push(user);
        chat.model = Some(ModelRef::new(&provider.id, &model.id));
        chat.updated_at = now;
        chat.refresh_title();
        let chat_clone = chat.clone();
        self.ai.chat.draft = TextEdit::new("");
        self.ai.chat.error = None;
        self.ai.chat.notice = None;
        self.ai.chat.suggestions.clear();
        self.ai.chat.menu = None;
        let assistant = Message::assistant(format!("a{}", chat_clone.messages.len()), now);
        let assistant_id = assistant.id.clone();
        if let Some(chat) = self
            .ai
            .chat
            .chats
            .iter_mut()
            .find(|chat| chat.id == selected_id)
        {
            chat.messages.push(assistant);
        }
        let _ = assistant_id;
        let mut chat_for_worker = chat_clone;
        chat_for_worker.messages.push(Message::assistant("a", now));
        let Some(store) = self.ai.store.as_ref() else {
            self.ai.chat.error =
                Some("Vault is unavailable; API keys cannot be resolved".to_owned());
            return;
        };
        let key = if provider.kind == ProviderKind::Cli {
            None
        } else {
            match store.provider_key(&provider) {
                Ok(key) => key,
                Err(error) => {
                    self.ai.chat.error = Some(error.to_string());
                    return;
                }
            }
        };
        if provider.kind != ProviderKind::Cli
            && key.as_deref().unwrap_or("").is_empty()
            && !(provider.is_loopback())
        {
            self.ai.chat.error = Some(format!(
                "{} has no API key. Add one in Settings → AI.",
                provider.name
            ));
            return;
        }
        let search_key = if self.ai.config.web_search && self.ai.config.search.engine.requires_key()
        {
            match store.search_key(&self.ai.config.search) {
                Ok(key) => key,
                Err(error) => {
                    self.ai.chat.error = Some(error.to_string());
                    return;
                }
            }
        } else {
            None
        };
        let wake = self.handle.clone();
        let config = self.ai.config.clone();
        let data_dir = self.data_dir.clone();
        let (rx, cancel) = spawn_completion(CompletionJob {
            config,
            data_dir,
            provider,
            model,
            key,
            search_key,
            chat: chat_for_worker,
            prepared,
            reasoning,
            wake,
        });
        self.ai.chat.stream = ConvoStream {
            streaming: true,
            rx: Some(rx),
            cancel: Some(cancel),
            search_trace: None,
            pending_tools: Vec::new(),
            status: Some("Thinking…".to_owned()),
        };
    }

    pub(crate) fn ai_send_chat(&mut self) {
        if !self.ai.config.enabled || self.ai.chat.stream.streaming {
            return;
        }
        let chat = self
            .ai
            .chat
            .selected
            .as_ref()
            .and_then(|id| self.ai.chat.chats.iter().find(|chat| &chat.id == id));
        let resolved = match chat {
            Some(chat) => self.ai_resolve_chat_model(chat),
            None => self
                .ai
                .config
                .effective_default_model()
                .map(|(provider, model)| {
                    (
                        provider.clone(),
                        model.clone(),
                        ModelRef::new(&provider.id, &model.id),
                    )
                }),
        };
        let Some((provider, model, _)) = resolved else {
            self.ai.chat.error = Some("No enabled AI model. Open Settings → AI.".to_owned());
            return;
        };
        let caps = provider.capabilities_for(&model);
        let prepared = match attachments::prepare_attachments(&caps, Vec::new()) {
            Ok(prepared) => prepared,
            Err(error) => {
                self.ai.chat.error = Some(error.to_string());
                return;
            }
        };
        let reasoning = if self.ai.chat.reasoning == ReasoningEffort::Auto {
            self.ai.config.reasoning_effort
        } else {
            self.ai.chat.reasoning
        };
        self.ai_chat_send_with_model(provider, model, prepared, reasoning);
    }

    pub(crate) fn ai_continue_quick(&mut self) {
        if !self.ai.config.enabled || self.ai.quick.stream.streaming {
            return;
        }
        let Some((provider, model, _)) = self.ai_resolve_chat_model(&self.ai.quick.chat) else {
            self.ai.quick.error = Some("No enabled AI model".to_owned());
            return;
        };
        let now = now_ms();
        let mut user = Message::user("continue", "Continue from where you left off.", now);
        user.id = format!("u{}", self.ai.quick.chat.messages.len());
        self.ai.quick.chat.messages.push(user);
        let assistant = Message::assistant(format!("a{}", self.ai.quick.chat.messages.len()), now);
        self.ai.quick.last_assistant_id = Some(assistant.id.clone());
        self.ai.quick.chat.messages.push(assistant);
        self.ai.quick.suggestions.clear();
        let reasoning = if self.ai.quick.reasoning == ReasoningEffort::Auto {
            self.ai.config.reasoning_effort
        } else {
            self.ai.quick.reasoning
        };
        // Build job directly using the chat already containing placeholder.
        self.ai_start_completion_existing(provider, model, Vec::new(), reasoning, true);
    }

    fn ai_start_completion_existing(
        &mut self,
        provider: ProviderConfig,
        model: ModelConfig,
        prepared: Vec<PreparedAttachment>,
        reasoning: ReasoningEffort,
        quick: bool,
    ) {
        let chat = if quick {
            self.ai.quick.chat.clone()
        } else {
            self.ai
                .chat
                .selected
                .as_ref()
                .and_then(|id| self.ai.chat.chats.iter().find(|chat| &chat.id == id))
                .cloned()
                .unwrap_or_else(|| Chat::new("draft", now_ms()))
        };
        let Some(store) = self.ai.store.as_ref() else {
            if quick {
                self.ai.quick.error = Some("Vault unavailable".to_owned());
            }
            return;
        };
        let key = if provider.kind == ProviderKind::Cli {
            None
        } else {
            match store.provider_key(&provider) {
                Ok(key) => key,
                Err(error) => {
                    if quick {
                        self.ai.quick.error = Some(error.to_string());
                    }
                    return;
                }
            }
        };
        let search_key = if self.ai.config.web_search && self.ai.config.search.engine.requires_key()
        {
            store.search_key(&self.ai.config.search).ok().flatten()
        } else {
            None
        };
        let wake = self.handle.clone();
        let (rx, cancel) = spawn_completion(CompletionJob {
            config: self.ai.config.clone(),
            data_dir: self.data_dir.clone(),
            provider,
            model,
            key,
            search_key,
            chat,
            prepared,
            reasoning,
            wake,
        });
        let stream = ConvoStream {
            streaming: true,
            rx: Some(rx),
            cancel: Some(cancel),
            search_trace: None,
            pending_tools: Vec::new(),
            status: Some("Thinking…".to_owned()),
        };
        if quick {
            self.ai.quick.stream = stream;
        } else {
            self.ai.chat.stream = stream;
        }
    }

    pub(crate) fn ai_regenerate_quick(&mut self) {
        if self.ai.quick.stream.streaming {
            return;
        }
        // Remove a trailing assistant message (and error) then re-run.
        while self
            .ai
            .quick
            .chat
            .messages
            .last()
            .is_some_and(|message| message.role == Role::Assistant)
        {
            self.ai.quick.chat.messages.pop();
        }
        if !self
            .ai
            .quick
            .chat
            .messages
            .last()
            .is_some_and(|message| message.role == Role::User)
        {
            self.ai.quick.error = Some("Nothing to regenerate".to_owned());
            return;
        }
        let Some((provider, model, _)) = self.ai_resolve_chat_model(&self.ai.quick.chat) else {
            self.ai.quick.error = Some("No enabled AI model".to_owned());
            return;
        };
        let now = now_ms();
        let assistant = Message::assistant(format!("a{}", self.ai.quick.chat.messages.len()), now);
        self.ai.quick.last_assistant_id = Some(assistant.id.clone());
        self.ai.quick.chat.messages.push(assistant);
        let reasoning = if self.ai.quick.reasoning == ReasoningEffort::Auto {
            self.ai.config.reasoning_effort
        } else {
            self.ai.quick.reasoning
        };
        self.ai_start_completion_existing(provider, model, Vec::new(), reasoning, true);
    }

    pub(crate) fn ai_new_quick_chat(&mut self) {
        self.ai_finalize_quick();
        self.ai.quick.stream.cancel();
        self.ai.quick.chat = Chat::new(new_chat_id(), now_ms());
        self.ai.quick.error = None;
        self.ai.quick.notice = None;
        self.ai.quick.suggestions.clear();
        self.ai.quick.attachments.clear();
        self.ai.quick.menu = None;
        self.query = TextEdit::new("");
        self.query.focused = true;
    }

    pub(crate) fn ai_copy_last(&mut self) {
        let text = self
            .ai
            .quick
            .chat
            .messages
            .iter()
            .rev()
            .find(|message| message.role == Role::Assistant && !message.content.trim().is_empty())
            .map(|message| message.content.clone());
        match text {
            Some(text) => match self.copy_text(&text) {
                Ok(()) => self.ai.quick.notice = Some("Copied last reply".to_owned()),
                Err(error) => self.ai.quick.error = Some(error),
            },
            None => self.ai.quick.notice = Some("No reply to copy yet".to_owned()),
        }
    }

    // --- Attachments --------------------------------------------------------

    pub(crate) fn ai_attach_inputs(&mut self, inputs: Vec<AttachmentInput>, quick: bool) {
        if quick {
            if let Some((provider, model, _)) = self.ai_resolve_chat_model(&self.ai.quick.chat) {
                let caps = provider.capabilities_for(&model);
                if let Err(error) = attachments::check_capabilities(&caps, &inputs) {
                    self.ai.quick.error = Some(error.to_string());
                    return;
                }
            }
            let remaining =
                attachments::MAX_ATTACHMENTS.saturating_sub(self.ai.quick.attachments.len());
            if inputs.len() > remaining {
                self.ai.quick.notice = Some(format!(
                    "At most {} attachments per message",
                    attachments::MAX_ATTACHMENTS
                ));
            }
            for input in inputs.into_iter().take(remaining) {
                self.ai.quick.attachments.push(input);
            }
            self.ai.quick.error = None;
        }
    }

    pub(crate) fn ai_attach_paths(&mut self, paths: &[PathBuf]) {
        let mut inputs = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("file")
                .to_owned();
            match std::fs::read(path) {
                Ok(bytes) if bytes.len() <= attachments::MAX_ATTACHMENT_BYTES => {
                    inputs.push(AttachmentInput {
                        mime: attachments::guess_mime(&name),
                        name,
                        bytes,
                    });
                }
                Ok(_) => {
                    self.ai.quick.error = Some(format!("{name} is too large to attach"));
                }
                Err(error) => {
                    self.ai.quick.error = Some(format!("Could not read {name}: {error}"));
                }
            }
        }
        if !inputs.is_empty() {
            self.ai_attach_inputs(inputs, true);
        }
    }

    /// Try to attach the current clipboard image/file list. Returns true when
    /// an attachment was consumed (text paste is handled by the text field).
    pub(crate) fn ai_paste_attachment(&mut self) -> bool {
        let Ok(snapshot) = ansa_clipboard::read_clipboard_snapshot() else {
            return false;
        };
        match &snapshot.content {
            ansa_clipboard::SnapshotContent::ImageData {
                bytes,
                encoding,
                width,
                height,
            } => {
                let content = ansa_clipboard::ClipboardContent::Image {
                    bytes: bytes.clone(),
                    encoding: *encoding,
                    width: *width,
                    height: *height,
                };
                let Some(png) = content.to_png_bytes() else {
                    self.ai.quick.error = Some("Clipboard image could not be decoded".to_owned());
                    return true;
                };
                self.ai_attach_inputs(
                    vec![AttachmentInput {
                        name: "clipboard.png".to_owned(),
                        mime: "image/png".to_owned(),
                        bytes: png,
                    }],
                    true,
                );
                true
            }
            ansa_clipboard::SnapshotContent::FileList(paths) => {
                let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
                self.ai_attach_paths(&paths);
                true
            }
            _ => false,
        }
    }

    // --- AI Chat window -----------------------------------------------------

    pub(crate) fn open_ai_chat(&mut self, tx: &mut Tx) {
        if !self.ai.config.enabled {
            self.ai.notice = Some("Enable AI in Settings → AI first".to_owned());
            return;
        }
        if let Some(store) = self.ai.store.as_ref() {
            match store.list_chats(&self.ai.config) {
                Ok(chats) => {
                    self.ai.chat.chats = chats;
                }
                Err(error) => {
                    self.ai.chat.error = Some(error.to_string());
                }
            }
        }
        self.ai.chat.loaded = true;
        let reopen = self.ai.config.reopen_recent;
        let now = now_ms();
        let recent = chat_to_reopen(
            &self.ai.chat.chats,
            reopen,
            self.ai.chat.last_closed_ms,
            now,
        )
        .map(|chat| chat.id.clone());
        let exists = self
            .ai
            .chat
            .selected
            .as_ref()
            .is_some_and(|id| self.ai.chat.chats.iter().any(|chat| &chat.id == id));
        if let Some(recent) = recent {
            self.ai.chat.selected = Some(recent);
        } else if !exists {
            self.ai.chat.selected = None;
        }
        self.ai.chat.open = true;
        self.ai.chat.error = None;
        if self.ai.chat_window.is_none() {
            self.ai.chat_window = Some(self.handle.open_shared_window(ai_chat_spec()));
        }
        if let Some(window) = &self.ai.chat_window {
            window.open();
            window.focus();
        }
        self.dismiss(false);
        let _ = tx;
    }

    pub(crate) fn ai_chat_selected(&self) -> Option<&Chat> {
        self.ai
            .chat
            .selected
            .as_ref()
            .and_then(|id| self.ai.chat.chats.iter().find(|chat| &chat.id == id))
    }

    pub(crate) fn ai_chat_selected_mut(&mut self) -> Option<&mut Chat> {
        let id = self.ai.chat.selected.clone()?;
        self.ai.chat.chats.iter_mut().find(|chat| chat.id == id)
    }

    pub(crate) fn ai_new_chat_window(&mut self) {
        if self.ai.chat.stream.streaming {
            self.ai_chat_stop_stream(true);
        }
        self.ai.chat.selected = None;
        self.ai.chat.draft = TextEdit::new("");
        self.ai.chat.error = None;
        self.ai.chat.notice = None;
        self.ai.chat.suggestions.clear();
        self.ai.chat.rename = None;
        self.ai.chat.menu = None;
    }

    pub(crate) fn ai_open_chat(&mut self, id: &str) {
        if self.ai.chat.stream.streaming {
            self.ai_chat_stop_stream(true);
        }
        if self.ai.chat.chats.iter().any(|chat| chat.id == id) {
            self.ai.chat.selected = Some(id.to_owned());
            self.ai.chat.draft = TextEdit::new("");
            self.ai.chat.error = None;
            self.ai.chat.notice = None;
            self.ai.chat.suggestions.clear();
            self.ai.chat.rename = None;
            self.ai.chat.menu = None;
        }
    }

    fn ai_chat_stop_stream(&mut self, save: bool) {
        self.ai.chat.stream.cancel();
        if save {
            self.ai_save_selected_chat();
        }
    }

    pub(crate) fn ai_save_selected_chat(&mut self) {
        let Some(chat) = self.ai_chat_selected_mut() else {
            return;
        };
        if chat.is_empty() {
            return;
        }
        chat.updated_at = now_ms();
        chat.refresh_title();
        let chat_clone = chat.clone();
        let config = self.ai.config.clone();
        if let Some(store) = self.ai.store.as_ref() {
            let _ = store.save_chat(&config, &chat_clone);
        }
    }

    pub(crate) fn ai_toggle_pin(&mut self) {
        let Some(pinned) = self.ai_chat_selected_mut().map(|chat| chat.toggle_pin()) else {
            return;
        };
        self.ai_save_selected_chat();
        self.ai.chat.notice = Some(if pinned { "Pinned" } else { "Unpinned" }.to_owned());
    }

    pub(crate) fn ai_delete_selected_chat(&mut self) {
        let Some(id) = self.ai.chat.selected.clone() else {
            return;
        };
        if self.ai.chat.stream.streaming {
            self.ai.chat.stream.cancel();
        }
        if let Some(store) = self.ai.store.as_ref() {
            let _ = store.delete_chat(&id);
        }
        self.ai.chat.chats.retain(|chat| chat.id != id);
        self.ai.chat.selected = self.ai.chat.chats.first().map(|chat| chat.id.clone());
        self.ai.chat.notice = Some("Deleted chat".to_owned());
    }

    pub(crate) fn ai_copy_selected_chat(&mut self) {
        let Some(chat) = self.ai_chat_selected() else {
            return;
        };
        let text = chat.to_plain_text();
        match self.copy_text(&text) {
            Ok(()) => self.ai.chat.notice = Some("Copied chat".to_owned()),
            Err(error) => self.ai.chat.error = Some(error),
        }
    }

    pub(crate) fn ai_export_selected_chat(&mut self) {
        let Some(chat) = self.ai_chat_selected() else {
            return;
        };
        let markdown = chat.to_markdown();
        let exports = self.data_dir.join("ai").join("exports");
        let file_name = format!(
            "{}.md",
            chat.title
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                .take(48)
                .collect::<String>()
        );
        let result = std::fs::create_dir_all(&exports)
            .and_then(|_| std::fs::write(exports.join(&file_name), markdown));
        match result {
            Ok(()) => {
                self.ai.chat.notice = Some(format!(
                    "Exported to {}",
                    exports.join(&file_name).display()
                ))
            }
            Err(error) => self.ai.chat.error = Some(format!("Export failed: {error}")),
        }
    }

    pub(crate) fn ai_begin_rename(&mut self) {
        let Some(chat) = self.ai_chat_selected() else {
            return;
        };
        self.ai.chat.rename = Some(TextEdit::new(&chat.title));
        self.ai.chat.menu = None;
        self.ai.chat.rename_revealed = true;
    }

    pub(crate) fn ai_confirm_rename(&mut self) {
        let Some(edit) = self.ai.chat.rename.take() else {
            return;
        };
        let title = edit.text.trim().to_owned();
        if title.is_empty() {
            self.ai.chat.error = Some("Chat name must not be empty".to_owned());
            return;
        }
        if let Some(chat) = self.ai_chat_selected_mut() {
            chat.rename(&title);
            self.ai_save_selected_chat();
        }
    }

    // --- Settings operations ------------------------------------------------

    pub(crate) fn ai_toggle_enabled(&mut self) {
        self.ai.config.enabled = !self.ai.config.enabled;
        if self.ai.config.enabled
            && self
                .ai
                .config
                .providers
                .iter()
                .all(|provider| !provider.enabled)
        {
            // Keep master toggle; provider stays user-controlled.
        }
        self.ai.settings_notice = Some(if self.ai.config.enabled {
            "AI enabled".to_owned()
        } else {
            "AI disabled".to_owned()
        });
        self.ai_commit();
    }

    pub(crate) fn ai_toggle_web_search(&mut self) {
        self.ai.config.web_search = !self.ai.config.web_search;
        self.ai.settings_notice = Some(format!(
            "Web search {}",
            if self.ai.config.web_search {
                "on"
            } else {
                "off"
            }
        ));
        if self.ai.config.web_search
            && self.ai.config.search.engine.requires_key()
            && self.ai.store.as_ref().is_some_and(|store| {
                store.search_key_status(&self.ai.config.search) != ansa_ai::KeyStatus::Bound
            })
        {
            self.ai.settings_error = Some(format!(
                "{} needs an API key below (or choose SearXNG / Custom for a local endpoint).",
                self.ai.config.search.engine.label()
            ));
        }
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_retention(&mut self) {
        self.ai.config.retention = match self.ai.config.retention {
            RetentionPreset::SevenDays => RetentionPreset::ThirtyDays,
            RetentionPreset::ThirtyDays => RetentionPreset::ThreeMonths,
            RetentionPreset::ThreeMonths => RetentionPreset::Forever,
            RetentionPreset::Forever => RetentionPreset::SevenDays,
        };
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_reopen(&mut self) {
        self.ai.config.reopen_recent = match self.ai.config.reopen_recent {
            ReopenRecent::Never => ReopenRecent::TwoMinutes,
            ReopenRecent::TwoMinutes => ReopenRecent::FiveMinutes,
            ReopenRecent::FiveMinutes => ReopenRecent::TenMinutes,
            ReopenRecent::TenMinutes => ReopenRecent::ThirtyMinutes,
            ReopenRecent::ThirtyMinutes => ReopenRecent::Never,
        };
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_reasoning(&mut self) {
        self.ai.config.reasoning_effort = next_reasoning(self.ai.config.reasoning_effort);
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_default_model(&mut self, backwards: bool) {
        let models = self.ai_available_models();
        if models.is_empty() {
            self.ai.config.default_model = None;
            self.ai_commit();
            return;
        }
        let index = self.ai.config.default_model.as_ref().and_then(|current| {
            models
                .iter()
                .position(|(reference, _)| reference == current)
        });
        let next = match (index, backwards) {
            (None, false) => Some(0),
            (None, true) => None,
            (Some(index), true) => index.checked_sub(1),
            (Some(index), false) if index + 1 < models.len() => Some(index + 1),
            (Some(_), false) => None,
        };
        self.ai.config.default_model = next.map(|index| models[index].0.clone());
        self.ai_commit();
    }

    pub(crate) fn ai_toggle_provider(&mut self, provider_id: &str) {
        if let Some(provider) = self
            .ai
            .config
            .providers
            .iter_mut()
            .find(|provider| provider.id == provider_id)
        {
            provider.enabled = !provider.enabled;
        }
        self.ai_commit();
    }

    pub(crate) fn ai_save_provider_fields(&mut self, provider_id: &str) {
        let base_key = format!("provider:{provider_id}:base_url");
        let name_key = format!("provider:{provider_id}:name");
        let headers_key = format!("provider:{provider_id}:headers");
        let cli_key = format!("provider:{provider_id}:cli_command");
        let env_key = format!("provider:{provider_id}:cli_env");
        let base_text = self.ai.field_text(&base_key).trim().to_owned();
        let name_text = self.ai.field_text(&name_key).trim().to_owned();
        let headers_text = self.ai.field_text(&headers_key).trim().to_owned();
        let cli_text = self.ai.field_text(&cli_key).trim().to_owned();
        let env_text = self.ai.field_text(&env_key).trim().to_owned();
        let Some(provider) = self
            .ai
            .config
            .providers
            .iter_mut()
            .find(|provider| provider.id == provider_id)
        else {
            return;
        };
        if !name_text.is_empty() {
            provider.name = name_text;
        }
        if provider.kind != ProviderKind::Cli {
            provider.base_url = base_text;
            let mut headers = Vec::new();
            for part in headers_text
                .split(';')
                .map(str::trim)
                .filter(|part| !part.is_empty())
            {
                let Some((name, value)) = part.split_once(':') else {
                    self.ai.settings_error =
                        Some(format!("Header entry {part:?} must be Name: value"));
                    return;
                };
                headers.push(ansa_ai::HeaderPair {
                    name: name.trim().to_owned(),
                    value: value.trim().to_owned(),
                });
            }
            provider.extra_headers = headers;
        } else if let Some(cli) = provider.cli.as_mut() {
            cli.command = if cli_text.is_empty() {
                None
            } else {
                Some(cli_text)
            };
            let mut env = BTreeMap::new();
            for part in env_text
                .split(';')
                .map(str::trim)
                .filter(|part| !part.is_empty())
            {
                let Some((name, value)) = part.split_once('=') else {
                    self.ai.settings_error =
                        Some(format!("Environment entry {part:?} must be KEY=value"));
                    return;
                };
                env.insert(name.trim().to_owned(), value.trim().to_owned());
            }
            cli.env = env;
        }
        if self.ai_commit() {
            self.ai.settings_notice = Some("Provider saved".to_owned());
        } else {
            self.ai.settings_error = self
                .ai
                .settings_error
                .take()
                .or_else(|| Some("Could not save provider".to_owned()));
        }
    }

    pub(crate) fn ai_save_provider_key(&mut self, provider_id: &str) {
        let key_name = format!("provider:{provider_id}:key");
        let secret = self.ai.field_text(&key_name).trim().to_owned();
        if secret.is_empty() {
            self.ai.settings_error = Some("Enter an API key first".to_owned());
            return;
        }
        let Some(store) = self.ai.store.as_ref() else {
            self.ai.settings_error = Some("Vault is unavailable".to_owned());
            return;
        };
        let config = &mut self.ai.config;
        match store.set_provider_key(config, provider_id, &secret) {
            Ok(_) => {
                self.ai.set_field(&key_name, "");
                self.ai.settings_notice =
                    Some("API key stored in the OS vault (bound to base URL)".to_owned());
                self.ai.settings_error = None;
                self.ai_store_save();
            }
            Err(error) => self.ai.settings_error = Some(error.to_string()),
        }
    }

    pub(crate) fn ai_remove_provider_key(&mut self, provider_id: &str) {
        let Some(store) = self.ai.store.as_ref() else {
            return;
        };
        match store.remove_provider_key(&mut self.ai.config, provider_id) {
            Ok(()) => {
                self.ai.settings_notice = Some("API key removed".to_owned());
                let _ = self.ai_store_save();
            }
            Err(error) => self.ai.settings_error = Some(error.to_string()),
        }
    }

    pub(crate) fn ai_toggle_provider_model(&mut self, provider_id: &str, model_id: &str) {
        if let Some(provider) = self
            .ai
            .config
            .providers
            .iter_mut()
            .find(|provider| provider.id == provider_id)
            && let Some(model) = provider
                .models
                .iter_mut()
                .find(|model| model.id == model_id)
        {
            model.enabled = !model.enabled;
        }
        self.ai_commit();
    }

    pub(crate) fn ai_add_provider_model(&mut self, provider_id: &str) {
        let key = format!("provider:{provider_id}:model_new");
        let model_id = self.ai.field_text(&key).trim().to_owned();
        if model_id.is_empty() {
            return;
        }
        let Some(provider) = self
            .ai
            .config
            .providers
            .iter_mut()
            .find(|provider| provider.id == provider_id)
        else {
            return;
        };
        if !provider.models.iter().any(|model| model.id == model_id) {
            provider
                .models
                .push(ModelConfig::new(&model_id, 128_000, 0.0, 0.0));
        }
        self.ai.set_field(&key, "");
        self.ai_commit();
    }

    pub(crate) fn ai_list_models(&mut self, provider_id: &str) {
        let Some(provider) = self.ai.config.provider(provider_id).cloned() else {
            return;
        };
        let Some(store) = self.ai.store.as_ref() else {
            self.ai.settings_error = Some("Vault is unavailable".to_owned());
            return;
        };
        let key = match store.provider_key(&provider) {
            Ok(key) => key,
            Err(error) => {
                self.ai.settings_error = Some(error.to_string());
                return;
            }
        };
        if provider.kind != ProviderKind::Cli
            && key.as_deref().unwrap_or("").is_empty()
            && !(provider.is_loopback())
        {
            self.ai.settings_error = Some("Add an API key before listing models".to_owned());
            return;
        }
        self.ai.list_pending = Some(provider_id.to_owned());
        let wake = self.handle.clone();
        let (tx, rx) = mpsc::channel();
        let id = provider_id.to_owned();
        std::thread::spawn(move || {
            let transport = ReqwestTransport;
            let result = provider::list_models(&transport, &provider, key.as_deref())
                .map_err(|error| error.to_string());
            let _ = tx.send(ListModelsEvent::Done {
                provider_id: id,
                result,
            });
            wake.wake();
        });
        self.ai.list_rx = Some(rx);
    }

    pub(crate) fn ai_toggle_cli_restriction(&mut self, provider_id: &str, which: &str) {
        if let Some(cli) = self
            .ai
            .config
            .providers
            .iter_mut()
            .find(|provider| provider.id == provider_id)
            .and_then(|provider| provider.cli.as_mut())
        {
            match which {
                "tools" => cli.restrictions.disable_tools = !cli.restrictions.disable_tools,
                "shell" => cli.restrictions.disable_shell = !cli.restrictions.disable_shell,
                "files" => cli.restrictions.restrict_files = !cli.restrictions.restrict_files,
                "cursor" => cli.restrictions.cursor_ask_mode = !cli.restrictions.cursor_ask_mode,
                "mcp" => cli.restrictions.deny_mcp = !cli.restrictions.deny_mcp,
                _ => {}
            }
        }
        self.ai_commit();
        self.ai_refresh_cli();
    }

    // --- MCP / search / quick action settings operations --------------------

    pub(crate) fn ai_save_search_key(&mut self) {
        let key = self.ai.field_text("ai.search_key").trim().to_owned();
        if key.is_empty() {
            self.ai.settings_error = Some("Enter a search API key".to_owned());
            return;
        }
        let Some(store) = self.ai.store.as_ref() else {
            self.ai.settings_error = Some("Vault is unavailable".to_owned());
            return;
        };
        match store.set_search_key(&mut self.ai.config, &key) {
            Ok(_) => {
                self.ai.set_field("ai.search_key", "");
                self.ai.settings_notice = Some("Search key stored in the vault".to_owned());
                self.ai.settings_error = None;
                let _ = self.ai_store_save();
            }
            Err(error) => self.ai.settings_error = Some(error.to_string()),
        }
    }

    pub(crate) fn ai_cycle_search_engine(&mut self) {
        let next = match self.ai.config.search.engine {
            SearchEngine::Brave => SearchEngine::Tavily,
            SearchEngine::Tavily => SearchEngine::Searxng,
            SearchEngine::Searxng => SearchEngine::Custom,
            SearchEngine::Custom => SearchEngine::Brave,
        };
        self.ai.config.search.engine = next;
        let endpoint = next.default_endpoint().to_owned();
        self.ai.config.search.endpoint = endpoint.clone();
        self.ai.set_field("ai.search_endpoint", &endpoint);
        self.ai_commit();
    }

    pub(crate) fn ai_add_mcp_server(&mut self) {
        let name = self.ai.field_text("mcp:new:name").trim().to_owned();
        let handle = self
            .ai
            .field_text("mcp:new:handle")
            .trim()
            .to_ascii_lowercase();
        let transport_kind = self
            .ai
            .field_text("mcp:new:turn")
            .trim()
            .to_ascii_lowercase();
        if name.is_empty() || handle.is_empty() {
            self.ai.settings_error = Some("MCP server needs a name and handle".to_owned());
            return;
        }
        if self
            .ai
            .config
            .mcp_servers
            .iter()
            .any(|server| server.handle == handle)
        {
            self.ai.settings_error =
                Some("An MCP server with that handle already exists".to_owned());
            return;
        }
        let id: String = handle
            .chars()
            .map(|ch| {
                if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_' {
                    ch
                } else {
                    '-'
                }
            })
            .collect();
        let transport = if transport_kind == "command" {
            let command = self.ai.field_text("mcp:new:command").trim().to_owned();
            let args = self
                .ai
                .field_text("mcp:new:args")
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let mut env = BTreeMap::new();
            for part in self
                .ai
                .field_text("mcp:new:env")
                .split(';')
                .map(str::trim)
                .filter(|part| !part.is_empty())
            {
                if let Some((key, value)) = part.split_once('=') {
                    env.insert(key.trim().to_owned(), value.trim().to_owned());
                }
            }
            McpTransport::Command { command, args, env }
        } else {
            McpTransport::Http {
                url: self.ai.field_text("mcp:new:url").trim().to_owned(),
            }
        };
        let auth_url = self.ai.field_text("mcp:new:oauth_auth").trim().to_owned();
        let auth = if !auth_url.is_empty() {
            McpAuthConfig::OAuth {
                auth_url,
                token_url: self.ai.field_text("mcp:new:oauth_token").trim().to_owned(),
                client_id: self.ai.field_text("mcp:new:client_id").trim().to_owned(),
                scopes: Vec::new(),
                redirect_port: 53682,
            }
        } else {
            McpAuthConfig::None
        };
        let server = McpServerConfig {
            id,
            handle,
            name,
            enabled: true,
            transport,
            auth,
            timeout_secs: 30,
            start_timeout_secs: 30,
        };
        if let Err(error) = ansa_ai::config::validate_mcp_server(&server) {
            self.ai.settings_error = Some(error.to_string());
            return;
        }
        self.ai_prepare_mcp_fields(&server);
        let header_secret = self.ai.field_text("mcp:new:secret").trim().to_owned();
        self.ai.config.mcp_servers.push(server);
        if !header_secret.is_empty() {
            if let Some(entry) = self.ai.config.mcp_servers.last_mut() {
                entry.auth = McpAuthConfig::Header {
                    name: "authorization".to_owned(),
                    secret_alias: None,
                };
            }
            if let (Some(store), Some(entry)) =
                (self.ai.store.as_ref(), self.ai.config.mcp_servers.last())
            {
                let _ = store.set_mcp_secret(entry, &header_secret);
            }
        }
        for key in [
            "mcp:new:name",
            "mcp:new:handle",
            "mcp:new:url",
            "mcp:new:command",
            "mcp:new:args",
            "mcp:new:env",
            "mcp:new:oauth_auth",
            "mcp:new:oauth_token",
            "mcp:new:client_id",
            "mcp:new:turn",
        ] {
            self.ai.set_field(key, "");
        }
        self.ai.set_field("mcp:new:secret", "");
        if self.ai_commit() {
            self.ai.settings_notice = Some("MCP server added".to_owned());
        }
    }

    pub(crate) fn ai_toggle_mcp_server(&mut self, server_id: &str) {
        if let Some(server) = self
            .ai
            .config
            .mcp_servers
            .iter_mut()
            .find(|server| server.id == server_id)
        {
            server.enabled = !server.enabled;
        }
        self.ai_commit();
    }

    pub(crate) fn ai_delete_mcp_server(&mut self, server_id: &str) {
        if let Some(server) = self
            .ai
            .config
            .mcp_servers
            .iter()
            .find(|server| server.id == server_id)
            .cloned()
        {
            if let Some(store) = self.ai.store.as_ref() {
                let _ = store.remove_mcp_secret(&server);
            }
        }
        self.ai
            .config
            .mcp_servers
            .retain(|server| server.id != server_id);
        self.ai.mcp_tools.remove(server_id);
        self.ai.mcp_status.remove(server_id);
        if self.ai_commit() {
            self.ai.settings_notice = Some("MCP server removed".to_owned());
        }
    }

    pub(crate) fn ai_save_mcp_fields(&mut self, server_id: &str) {
        let name_key = format!("mcp:{server_id}:name");
        let handle_key = format!("mcp:{server_id}:handle");
        let url_key = format!("mcp:{server_id}:url");
        let command_key = format!("mcp:{server_id}:command");
        let args_key = format!("mcp:{server_id}:args");
        let env_key = format!("mcp:{server_id}:env");
        let oauth_auth_key = format!("mcp:{server_id}:oauth_auth");
        let oauth_token_key = format!("mcp:{server_id}:oauth_token");
        let client_id_key = format!("mcp:{server_id}:client_id");
        let oauth_auth = self.ai.field_text(&oauth_auth_key).trim().to_owned();
        let oauth_token = self.ai.field_text(&oauth_token_key).trim().to_owned();
        let oauth_client = self.ai.field_text(&client_id_key).trim().to_owned();
        let name = self.ai.field_text(&name_key).trim().to_owned();
        let handle = self.ai.field_text(&handle_key).trim().to_owned();
        let url = self.ai.field_text(&url_key).trim().to_owned();
        let command = self.ai.field_text(&command_key).trim().to_owned();
        let args: Vec<String> = self
            .ai
            .field_text(&args_key)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut env = BTreeMap::new();
        for part in self
            .ai
            .field_text(&env_key)
            .split(';')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            if let Some((key, value)) = part.split_once('=') {
                env.insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }
        let Some(server) = self
            .ai
            .config
            .mcp_servers
            .iter_mut()
            .find(|server| server.id == server_id)
        else {
            return;
        };
        if !name.is_empty() {
            server.name = name;
        }
        if !handle.is_empty() {
            server.handle = handle;
        }
        if matches!(server.transport, McpTransport::Http { .. }) && !url.is_empty() {
            server.transport = McpTransport::Http { url };
        } else if matches!(server.transport, McpTransport::Command { .. }) && !command.is_empty() {
            server.transport = McpTransport::Command { command, args, env };
        }
        if matches!(server.transport, McpTransport::Http { .. })
            && !oauth_auth.is_empty()
            && !oauth_token.is_empty()
            && !oauth_client.is_empty()
        {
            let (scopes, redirect_port) = match &server.auth {
                McpAuthConfig::OAuth {
                    scopes,
                    redirect_port,
                    ..
                } => (scopes.clone(), *redirect_port),
                _ => (Vec::new(), 53682),
            };
            server.auth = McpAuthConfig::OAuth {
                auth_url: oauth_auth,
                token_url: oauth_token,
                client_id: oauth_client,
                scopes,
                redirect_port,
            };
        }
        if self.ai_commit() {
            self.ai.settings_notice = Some("MCP server saved".to_owned());
        }
    }

    pub(crate) fn ai_save_mcp_secret(&mut self, server_id: &str) {
        let key = format!("mcp:{server_id}:secret");
        let value = self.ai.field_text(&key).trim().to_owned();
        if value.is_empty() {
            self.ai.settings_error = Some("Enter a credential first".to_owned());
            return;
        }
        let Some(server) = self
            .ai
            .config
            .mcp_servers
            .iter()
            .find(|server| server.id == server_id)
            .cloned()
        else {
            return;
        };
        let Some(store) = self.ai.store.as_ref() else {
            self.ai.settings_error = Some("Vault unavailable".to_owned());
            return;
        };
        match store.set_mcp_secret(&server, &value) {
            Ok(()) => {
                self.ai.set_field(&key, "");
                self.ai.settings_notice = Some("MCP credential stored in the vault".to_owned());
                self.ai.settings_error = None;
            }
            Err(error) => self.ai.settings_error = Some(error.to_string()),
        }
    }

    pub(crate) fn ai_test_mcp_server(&mut self, server_id: &str) {
        self.ai_spawn_mcp(server_id, McpOp::Test);
    }

    pub(crate) fn ai_start_mcp_server(&mut self, server_id: &str) {
        self.ai_spawn_mcp(server_id, McpOp::Start);
    }

    pub(crate) fn ai_stop_mcp_server(&mut self, server_id: &str) {
        self.ai.mcp_tools.remove(server_id);
        self.ai
            .mcp_status
            .insert(server_id.to_owned(), "Stopped".to_owned());
    }

    pub(crate) fn ai_oauth_mcp_server(&mut self, server_id: &str) {
        self.ai.oauth_pending = Some(server_id.to_owned());
        self.ai_spawn_mcp(server_id, McpOp::OAuth);
    }

    fn ai_spawn_mcp(&mut self, server_id: &str, op: McpOp) {
        let Some(server) = self
            .ai
            .config
            .mcp_servers
            .iter()
            .find(|server| server.id == server_id)
            .cloned()
        else {
            return;
        };
        if !self.ai.config.mcp_enabled {
            self.ai.settings_error = Some("Enable MCP first".to_owned());
            return;
        }
        self.ai.settings_error = None;
        self.ai.mcp_status.insert(
            server_id.to_owned(),
            match op {
                McpOp::Test => "Testing…".to_owned(),
                McpOp::Start => "Starting…".to_owned(),
                McpOp::OAuth => "Waiting for browser sign-in…".to_owned(),
            },
        );
        let config = self.ai.config.clone();
        let data_dir = self.data_dir.clone();
        let wake = self.handle.clone();
        let (tx, rx) = mpsc::channel();
        let id = server_id.to_owned();
        std::thread::spawn(move || {
            let result = (|| -> Result<Vec<McpTool>, String> {
                let store = AiStore::open(&data_dir).map_err(|error| error.to_string())?;
                let transport: Arc<dyn HttpTransport> = Arc::new(ReqwestTransport);
                match op {
                    McpOp::Test | McpOp::Start => {
                        let mut manager = mcp::McpManager::new();
                        let (client, tools) =
                            mcp::connect_server(&server, &store, transport.clone())
                                .map_err(|error| error.to_string())?;
                        drop(client);
                        let _ = &mut manager;
                        Ok(tools)
                    }
                    McpOp::OAuth => {
                        let pair = mcp::pkce_pair().map_err(|error| error.to_string())?;
                        let state = mcp::random_state().map_err(|error| error.to_string())?;
                        let url = mcp::build_authorize_url(&server, &state, &pair.challenge)
                            .map_err(|error| error.to_string())?;
                        ansa_platform_api::open_url(&url).map_err(|error| error.to_string())?;
                        let port = match &server.auth {
                            McpAuthConfig::OAuth { redirect_port, .. } => *redirect_port,
                            _ => return Err("Server is not configured for OAuth".to_owned()),
                        };
                        let code =
                            mcp::wait_for_oauth_callback(port, &state, Duration::from_secs(180))
                                .map_err(|error| error.to_string())?;
                        let token = mcp::exchange_oauth_code(
                            transport.as_ref(),
                            &server,
                            &code,
                            &pair.verifier,
                        )
                        .map_err(|error| error.to_string())?;
                        mcp::store_oauth_token(&store, &server, &token)
                            .map_err(|error| error.to_string())?;
                        let _ = &config;
                        Ok(Vec::new())
                    }
                }
            })();
            let event = match op {
                McpOp::Test => {
                    let (tools, error) = match result {
                        Ok(tools) => (tools, None),
                        Err(error) => (Vec::new(), Some(error)),
                    };
                    McpUiEvent::Tested {
                        server_id: id,
                        tools,
                        error,
                    }
                }
                McpOp::Start => {
                    let (tools, error) = match result {
                        Ok(tools) => (tools, None),
                        Err(error) => (Vec::new(), Some(error)),
                    };
                    McpUiEvent::Started {
                        server_id: id,
                        tools,
                        error,
                    }
                }
                McpOp::OAuth => McpUiEvent::OAuth {
                    server_id: id,
                    error: result.err(),
                },
            };
            let _ = tx.send(event);
            wake.wake();
        });
        self.ai.mcp_rx = Some(rx);
    }

    pub(crate) fn ai_cycle_mcp_trust(&mut self) {
        self.ai.config.mcp_trust = match self.ai.config.mcp_trust {
            McpTrust::AskEachChat => McpTrust::AlwaysAllow,
            McpTrust::AlwaysAllow => McpTrust::NeverAllow,
            McpTrust::NeverAllow => McpTrust::AskEachChat,
        };
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_mcp_rounds(&mut self) {
        let limits = &mut self.ai.config.mcp_limits;
        limits.max_tool_rounds = match limits.max_tool_rounds {
            1..=3 => 4,
            4..=7 => 8,
            8..=15 => 16,
            _ => 4,
        };
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_mcp_result_size(&mut self) {
        let limits = &mut self.ai.config.mcp_limits;
        limits.max_tool_result_bytes = match limits.max_tool_result_bytes {
            0..=16_384 => 32_768,
            16_385..=32_768 => 65_536,
            32_769..=65_536 => 131_072,
            _ => 16_384,
        };
        self.ai_commit();
    }

    pub(crate) fn ai_toggle_mcp(&mut self) {
        self.ai.config.mcp_enabled = !self.ai.config.mcp_enabled;
        if !self.ai.config.mcp_enabled {
            self.ai.mcp_tools.clear();
            self.ai.mcp_status.clear();
        }
        self.ai_commit();
    }

    // --- Quick actions settings --------------------------------------------

    pub(crate) fn ai_toggle_quick_actions(&mut self) {
        self.ai.config.quick_actions.enabled = !self.ai.config.quick_actions.enabled;
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_qa_translate_engine(&mut self) {
        self.ai.config.quick_actions.translate_engine =
            match self.ai.config.quick_actions.translate_engine {
                TranslateEngine::Model => TranslateEngine::LocalOllama,
                TranslateEngine::LocalOllama => TranslateEngine::Model,
            };
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_qa_shared_model(&mut self) {
        let models = self.ai_available_models();
        let current = self.ai.config.quick_actions.shared_model.as_ref();
        let index = current.and_then(|current| models.iter().position(|(m, _)| m == current));
        let next = match index {
            None => models.first().map(|(m, _)| m.clone()),
            Some(index) if index + 1 < models.len() => Some(models[index + 1].0.clone()),
            Some(_) => None,
        };
        self.ai.config.quick_actions.shared_model = next;
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_qa_reasoning(&mut self) {
        self.ai.config.quick_actions.reasoning_effort =
            next_reasoning(self.ai.config.quick_actions.reasoning_effort);
        self.ai_commit();
    }

    pub(crate) fn ai_toggle_action(&mut self, action_id: &str) {
        if let Some(action) = self
            .ai
            .config
            .quick_actions
            .actions
            .iter_mut()
            .find(|action| action.id == action_id)
        {
            action.enabled = !action.enabled;
        }
        self.ai_commit();
    }

    pub(crate) fn ai_save_action_fields(&mut self, action_id: &str) {
        let name_key = format!("qa:{action_id}:name");
        let prompt_key = format!("qa:{action_id}:prompt");
        let shortcut_key = format!("qa:{action_id}:shortcut");
        let icon_key = format!("qa:{action_id}:icon");
        let icon = self.ai.field_text(&icon_key).trim().to_owned();
        let name = self.ai.field_text(&name_key).trim().to_owned();
        let prompt = self.ai.field_text(&prompt_key).trim().to_owned();
        let shortcut_text = self.ai.field_text(&shortcut_key).trim().to_owned();
        let shortcut = if shortcut_text.is_empty() {
            None
        } else {
            Some(shortcut_text)
        };
        let Some(action) = self
            .ai
            .config
            .quick_actions
            .actions
            .iter_mut()
            .find(|action| action.id == action_id)
        else {
            return;
        };
        if !name.is_empty() {
            action.name = name;
        }
        if !prompt.is_empty() {
            action.prompt = prompt;
        }
        if !icon.is_empty() {
            action.icon = icon;
        }
        action.shortcut = shortcut;
        if let Err(error) = quick_actions::validate_quick_actions(&self.ai.config.quick_actions) {
            self.ai.settings_error = Some(error.to_string());
            return;
        }
        if self.ai_commit() {
            self.ai.settings_notice = Some("Quick Action saved".to_owned());
        }
    }

    pub(crate) fn ai_restore_action_prompt(&mut self, action_id: &str) {
        let mut restored = None;
        if let Some(action) = self
            .ai
            .config
            .quick_actions
            .actions
            .iter_mut()
            .find(|action| action.id == action_id)
            && quick_actions::restore_default_prompt(action)
        {
            restored = Some(action.prompt.clone());
        }
        if let Some(prompt) = restored {
            self.ai
                .set_field(&format!("qa:{action_id}:prompt"), &prompt);
            self.ai_commit();
            self.ai.settings_notice = Some("Default prompt restored".to_owned());
        }
    }

    pub(crate) fn ai_cycle_action_model(&mut self, action_id: &str) {
        let models = self.ai_available_models();
        let Some(action) = self
            .ai
            .config
            .quick_actions
            .actions
            .iter_mut()
            .find(|action| action.id == action_id)
        else {
            return;
        };
        let index = action
            .model
            .as_ref()
            .and_then(|current| models.iter().position(|(m, _)| m == current));
        action.model = match index {
            None => models.first().map(|(m, _)| m.clone()),
            Some(index) if index + 1 < models.len() => Some(models[index + 1].0.clone()),
            Some(_) => None,
        };
        self.ai_commit();
    }

    pub(crate) fn ai_cycle_action_reasoning(&mut self, action_id: &str) {
        if let Some(action) = self
            .ai
            .config
            .quick_actions
            .actions
            .iter_mut()
            .find(|action| action.id == action_id)
        {
            action.reasoning_effort = match action.reasoning_effort {
                None => Some(ReasoningEffort::Auto),
                Some(ReasoningEffort::Auto) => Some(ReasoningEffort::Off),
                Some(ReasoningEffort::Off) => Some(ReasoningEffort::Low),
                Some(ReasoningEffort::Low) => Some(ReasoningEffort::Medium),
                Some(ReasoningEffort::Medium) => Some(ReasoningEffort::High),
                Some(ReasoningEffort::High) => None,
            };
        }
        self.ai_commit();
    }

    pub(crate) fn ai_add_custom_action(&mut self) {
        let name = self.ai.field_text("qa:new:name").trim().to_owned();
        let prompt = self.ai.field_text("qa:new:prompt").trim().to_owned();
        let icon = self.ai.field_text("qa:new:icon").trim().to_owned();
        if name.is_empty() || prompt.is_empty() {
            self.ai.settings_error = Some("Custom action needs a name and prompt".to_owned());
            return;
        }
        let base = name
            .to_ascii_lowercase()
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
            .collect::<String>();
        let mut id = base.trim_matches('-').to_owned();
        if id.is_empty() {
            id = "custom".to_owned();
        }
        if self
            .ai
            .config
            .quick_actions
            .actions
            .iter()
            .any(|action| action.id == id)
        {
            id = format!("{id}-{}", self.ai.config.quick_actions.actions.len() + 1);
        }
        let icon = if icon.is_empty() {
            "edit".to_owned()
        } else {
            icon
        };
        let action = quick_actions::new_custom_action(&id, &name, &icon, &prompt);
        self.ai.config.quick_actions.actions.push(action);
        self.ai.set_field("qa:new:name", "");
        self.ai.set_field("qa:new:prompt", "");
        self.ai.set_field("qa:new:icon", "edit");
        self.ai_prepare_fields();
        if self.ai_commit() {
            self.ai.settings_notice = Some("Custom Quick Action added".to_owned());
        }
    }

    pub(crate) fn ai_delete_action(&mut self, action_id: &str) {
        self.ai
            .config
            .quick_actions
            .actions
            .retain(|action| action.id != action_id || action.builtin.is_some());
        self.ai_commit();
    }

    // --- Quick Actions runtime ---------------------------------------------

    pub(crate) fn ai_trigger_quick_action(&mut self, action_id: &str, tx: &mut Tx) {
        if !self.ai.config.enabled || !self.ai.config.quick_actions.enabled {
            self.ai.notice = Some("Quick Actions are off (Settings → Quick Actions)".to_owned());
            return;
        }
        if self
            .ai
            .qa_panel
            .as_ref()
            .is_some_and(|panel| panel.panel.streaming)
        {
            self.ai.notice = Some("Another Quick Action is still running".to_owned());
            return;
        }
        let Some(action) = self
            .ai
            .config
            .quick_actions
            .actions
            .iter()
            .find(|action| action.id == action_id && action.enabled)
            .cloned()
        else {
            return;
        };
        // Capture where to paste back before hiding the launcher. When the
        // launcher is visible its foreground is ansa itself, so reuse the
        // target captured when it was summoned (the previous application).
        if !self.visible {
            self.capture_insertion_target();
        }
        let target = self.local.insertion_target.clone();
        if self.visible {
            self.dismiss(false);
        }
        // Pre-resolve keys on the UI thread (vault is opened here).
        let mut keys: BTreeMap<String, Option<String>> = BTreeMap::new();
        if let Some(store) = self.ai.store.as_ref() {
            for provider in &self.ai.config.providers {
                if provider.kind != ProviderKind::Cli {
                    keys.insert(
                        provider.id.clone(),
                        store.provider_key(provider).ok().flatten(),
                    );
                }
            }
        }
        let panel = QuickActionPanel::new(&action.id, &action.name, action.output, "");
        self.ai.qa_panel = Some(QuickPanelState {
            panel,
            target: target.clone(),
        });
        self.ai.qa_window = Some(self.handle.open_shared_window(quick_action_spec()));
        if let Some(window) = &self.ai.qa_window {
            window.open();
            window.focus();
        }
        let wake = self.handle.clone();
        let (rx, cancel) = spawn_quick_action(
            self.ai.config.clone(),
            action_id.to_owned(),
            self.data_dir.clone(),
            keys,
            wake,
        );
        self.ai.qa_rx = Some(rx);
        self.ai.qa_cancel = Some(cancel);
        let _ = tx;
    }

    pub(crate) fn ai_cancel_quick_action(&mut self) {
        if let Some(cancel) = self.ai.qa_cancel.take() {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(panel) = self.ai.qa_panel.as_mut() {
            panel.panel.streaming = false;
            panel.panel.notice = Some("Cancelled".to_owned());
        }
    }

    pub(crate) fn ai_quick_action_copy(&mut self) {
        let Some(panel) = self.ai.qa_panel.as_ref() else {
            return;
        };
        let text = panel.panel.result.clone();
        if text.is_empty() {
            return;
        }
        match self.copy_text(&text) {
            Ok(()) => {
                if let Some(panel) = self.ai.qa_panel.as_mut() {
                    panel.panel.copied = true;
                    panel.panel.notice = Some("Copied result".to_owned());
                }
            }
            Err(error) => {
                if let Some(panel) = self.ai.qa_panel.as_mut() {
                    panel.panel.notice = Some(format!("Copy failed: {error}"));
                }
            }
        }
    }

    pub(crate) fn ai_quick_action_replace(&mut self) {
        let Some(panel) = self.ai.qa_panel.as_ref() else {
            return;
        };
        if panel.panel.streaming || panel.panel.result.trim().is_empty() {
            return;
        }
        let text = panel.panel.result.clone();
        let target = panel.target.clone();
        let outcome = match run_insertion_paste(text.clone(), target, true, self.native_hwnd()) {
            Ok(ansa_clipboard::InsertionOutcome::Inserted { .. }) => Ok(()),
            Ok(other) => Err(match other {
                ansa_clipboard::InsertionOutcome::CopyFallback { reason, .. } => reason,
                ansa_clipboard::InsertionOutcome::Denied { reason, .. } => reason,
                ansa_clipboard::InsertionOutcome::Unverified { reason, .. } => reason,
                _ => "destination did not confirm insertion".to_owned(),
            }),
            Err(error) => Err(error),
        };
        let outcome = quick_actions::finish_replace(outcome, &text, |value| self.copy_text(value));
        if let Some(panel) = self.ai.qa_panel.as_mut() {
            panel.panel.apply_replace_outcome(outcome.clone());
        }
        if outcome.replaced || outcome.copied_to_clipboard {
            self.ai_close_quick_action();
        }
    }

    pub(crate) fn ai_close_quick_action(&mut self) {
        if let Some(cancel) = self.ai.qa_cancel.take() {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(panel) = self.ai.qa_panel.as_ref() {
            if panel.panel.streaming {
                return;
            }
        }
        self.ai.qa_panel = None;
        self.ai.qa_rx = None;
        if let Some(window) = self.ai.qa_window.take() {
            window.close();
        }
    }
}

#[derive(Clone, Copy)]
enum McpOp {
    Test,
    Start,
    OAuth,
}

/// Completion worker job description.
pub(crate) struct CompletionJob {
    pub(crate) config: AiConfig,
    pub(crate) data_dir: PathBuf,
    pub(crate) provider: ProviderConfig,
    pub(crate) model: ModelConfig,
    pub(crate) key: Option<String>,
    pub(crate) search_key: Option<String>,
    pub(crate) chat: Chat,
    pub(crate) prepared: Vec<PreparedAttachment>,
    pub(crate) reasoning: ReasoningEffort,
    pub(crate) wake: AppHandle<Launcher>,
}

/// Spawn a completion worker (search, streaming, MCP tool rounds).
pub(crate) fn spawn_completion(job: CompletionJob) -> (Receiver<WorkerEvent>, Arc<AtomicBool>) {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = cancel.clone();
    std::thread::spawn(move || {
        let transport = ReqwestTransport;
        let wake = job.wake.clone();
        let send = |event: WorkerEvent| -> bool {
            let ok = tx.send(event).is_ok();
            wake.wake();
            ok
        };
        if job.provider.kind == ProviderKind::Cli {
            run_cli_worker(&job, &send, &cancel_worker);
            return;
        }
        run_api_worker(&job, &transport, &send, &cancel_worker);
    });
    (rx, cancel)
}

fn last_user_text(chat: &Chat) -> String {
    chat.messages
        .iter()
        .rev()
        .find(|message| message.role == Role::User)
        .map(|message| message.content.clone())
        .unwrap_or_default()
}

fn build_request_messages(chat: &Chat, prepared: &[PreparedAttachment]) -> Vec<ProviderMessage> {
    let last_user_id = chat
        .messages
        .iter()
        .rev()
        .find(|message| message.role == Role::User)
        .map(|message| message.id.clone());
    let mut messages = Vec::new();
    for message in &chat.messages {
        match message.role {
            Role::User => {
                let mut provider_message = ProviderMessage::user(message.content.clone());
                if Some(&message.id) == last_user_id.as_ref() {
                    provider_message.attachments = prepared.to_vec();
                }
                messages.push(provider_message);
            }
            Role::Assistant => {
                if message.content.trim().is_empty() && Some(&message.id) != last_user_id.as_ref() {
                    continue;
                }
                messages.push(ProviderMessage::assistant(message.content.clone()));
            }
        }
    }
    messages
}

fn run_cli_worker(
    job: &CompletionJob,
    send: &dyn Fn(WorkerEvent) -> bool,
    cancel: &Arc<AtomicBool>,
) {
    let text = last_user_text(&job.chat);
    let system = job.config.system_prompt();
    let mut collected = String::new();
    let result = cli::invoke_cli(
        &job.provider,
        &job.model,
        &text,
        system.as_deref(),
        &mut |line| {
            if cancel.load(Ordering::SeqCst) {
                return false;
            }
            if !collected.is_empty() {
                collected.push('\n');
            }
            collected.push_str(line);
            send(WorkerEvent::Text(format!("{line}\n")));
            true
        },
    );
    match result {
        Ok(reply) => {
            let (visible, _suggestions) = split_suggestions(&reply.text);
            let _ = send(WorkerEvent::Done {
                result: CompletionResult {
                    content: reply.text,
                    ..CompletionResult::default()
                },
                sources: Vec::new(),
                tool_calls: Vec::new(),
            });
            let _ = visible;
        }
        Err(AiError::Cancelled) => {
            let _ = send(WorkerEvent::Cancelled);
        }
        Err(error) => {
            let _ = send(WorkerEvent::Error(error.to_string()));
        }
    }
}

fn run_api_worker(
    job: &CompletionJob,
    transport: &ReqwestTransport,
    send: &dyn Fn(WorkerEvent) -> bool,
    cancel: &Arc<AtomicBool>,
) {
    let mut request = ProviderRequest::new(build_request_messages(&job.chat, &job.prepared));
    request.max_tokens = 4096;
    request.reasoning = job.reasoning;
    let mut system = job.config.system_prompt().unwrap_or_default();
    let user_text = last_user_text(&job.chat);
    let mut trace_for_sources: Option<SearchTrace> = None;
    if job.config.web_search && !user_text.trim().is_empty() {
        let query: String = user_text.chars().take(400).collect();
        match search::web_search_with_key(transport, &job.config, job.search_key.as_deref(), &query)
        {
            Ok(trace) => {
                if !send(WorkerEvent::Search(trace.clone())) {
                    return;
                }
                let context = search::format_search_context(&trace);
                if !context.is_empty() {
                    if !system.is_empty() {
                        system.push_str("\n\n");
                    }
                    system.push_str(&context);
                    system.push('\n');
                    system.push_str(search::citation_instructions());
                }
                trace_for_sources = Some(trace);
            }
            Err(error) => {
                let _ = send(WorkerEvent::Error(format!("Web search failed: {error}")));
                return;
            }
        }
    }
    request.system = if system.trim().is_empty() {
        None
    } else {
        Some(system)
    };

    // MCP tools (off unless enabled; offered only to tool-capable models).
    let mut manager = mcp::McpManager::new();
    let mut bindings: Vec<mcp::McpToolBinding> = Vec::new();
    if job.config.mcp_enabled && job.provider.capabilities_for(&job.model).tools {
        let mut tools_by_server: BTreeMap<String, Vec<McpTool>> = BTreeMap::new();
        if let Ok(store) = AiStore::open(&job.data_dir) {
            let arc_transport: Arc<dyn HttpTransport> = Arc::new(ReqwestTransport);
            let mentions = mcp::parse_mentions(&user_text, &job.config.mcp_servers);
            let relevant: Vec<String> = job
                .config
                .mcp_servers
                .iter()
                .filter(|server| server.enabled)
                .filter(|server| {
                    mentions.contains(&server.id)
                        || job.chat.selected_tools.contains_key(&server.id)
                        || job.config.mcp_trust == McpTrust::AlwaysAllow
                })
                .map(|server| server.id.clone())
                .collect();
            for server_id in relevant {
                if manager
                    .start_server(&job.config, &store, arc_transport.clone(), &server_id)
                    .is_ok()
                    && let Some(tools) = manager.tools(&server_id)
                {
                    tools_by_server.insert(server_id, tools.to_vec());
                }
            }
        }
        bindings = mcp::selected_bindings(
            &job.config,
            &job.chat,
            &tools_by_server,
            &job.provider,
            &job.model,
            &user_text,
        );
        request.tools = bindings.iter().map(mcp::tool_spec).collect();
    }

    let mut final_content = String::new();
    let mut final_reasoning = String::new();
    let mut total_usage = TokenUsage::default();
    let mut tool_records: Vec<ToolCallRecord> = Vec::new();
    let mut round = 0u32;
    loop {
        let mut round_content = String::new();
        let mut round_reasoning = String::new();
        let result = provider::stream_completion(
            transport,
            &job.provider,
            job.key.as_deref(),
            &job.model,
            &request,
            &mut |event| {
                if cancel.load(Ordering::SeqCst) {
                    return false;
                }
                match event {
                    StreamEvent::TextDelta(text) => {
                        round_content.push_str(&text);
                        send(WorkerEvent::Text(text))
                    }
                    StreamEvent::ReasoningDelta(text) => {
                        round_reasoning.push_str(&text);
                        send(WorkerEvent::Reasoning(text))
                    }
                    StreamEvent::Usage(usage) => {
                        if usage.prompt_tokens > 0 {
                            total_usage.prompt_tokens = usage.prompt_tokens;
                        }
                        if usage.completion_tokens > 0 {
                            total_usage.completion_tokens =
                                total_usage.completion_tokens.max(usage.completion_tokens);
                        }
                        true
                    }
                    StreamEvent::ToolCallDelta { .. } | StreamEvent::Done => true,
                }
            },
        );
        let result = match result {
            Ok(result) => result,
            Err(AiError::Cancelled) => {
                let _ = send(WorkerEvent::Cancelled);
                return;
            }
            Err(error) => {
                let _ = send(WorkerEvent::Error(error.to_string()));
                manager.stop_all();
                return;
            }
        };
        final_content.push_str(&round_content);
        final_reasoning.push_str(&round_reasoning);
        if result.usage.prompt_tokens > 0 {
            total_usage.prompt_tokens = total_usage.prompt_tokens.max(result.usage.prompt_tokens);
        }
        total_usage.completion_tokens += result.usage.completion_tokens;
        if result.tool_calls.is_empty() || request.tools.is_empty() {
            break;
        }
        if let Err(error) = mcp::check_round_budget(&job.config.mcp_limits, round) {
            let _ = send(WorkerEvent::Error(error.to_string()));
            manager.stop_all();
            return;
        }
        request.messages.push(ProviderMessage {
            role: provider::RequestRole::Assistant,
            text: result.content.clone(),
            attachments: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: result.tool_calls.clone(),
        });
        for (calls_this_round, call) in result.tool_calls.iter().enumerate() {
            if mcp::check_round_calls(&job.config.mcp_limits, calls_this_round as u32).is_err() {
                let _ = send(WorkerEvent::Error(
                    "Tool-call limit per round reached".to_owned(),
                ));
                manager.stop_all();
                return;
            }
            let Some(binding) = mcp::resolve_tool_name(&bindings, &call.name) else {
                request.messages.push(ProviderMessage::tool_result(
                    &call.id,
                    &call.name,
                    "Unknown tool",
                ));
                continue;
            };
            let arguments: serde_json::Value =
                serde_json::from_str(&call.arguments).unwrap_or_else(|_| serde_json::json!({}));
            let approval = mcp::approval_for(
                &job.config,
                &job.chat,
                &binding.server_id,
                &binding.tool.name,
            );
            let pending = ToolCallRecord {
                id: call.id.clone(),
                server: binding.server_handle.clone(),
                tool: binding.tool.name.clone(),
                arguments: call.arguments.chars().take(400).collect(),
                status: ToolCallStatus::Running,
                summary: None,
                duration_ms: None,
            };
            let _ = send(WorkerEvent::Tool(pending));
            let started = Instant::now();
            let outcome = mcp::call_tool_checked(
                &mut manager,
                &job.config,
                &job.chat,
                &binding.server_id,
                &binding.tool.name,
                arguments,
                approval,
            );
            let record = mcp::tool_record(
                &call.id,
                binding,
                &call.arguments,
                &outcome,
                started.elapsed().as_millis() as u64,
            );
            let _ = send(WorkerEvent::Tool(record.clone()));
            tool_records.push(record);
            let content = match outcome {
                Ok(value) => value,
                Err(error) => format!("Tool error: {error}"),
            };
            request
                .messages
                .push(ProviderMessage::tool_result(&call.id, &call.name, content));
        }
        round += 1;
    }
    manager.stop_all();
    let (visible_content, suggestions) = split_suggestions(&final_content);
    let _ = suggestions;
    let sources = trace_for_sources
        .as_ref()
        .map(|trace| search::cited_sources(&visible_content, trace))
        .unwrap_or_default();
    let _ = send(WorkerEvent::Done {
        result: CompletionResult {
            content: final_content,
            reasoning: final_reasoning,
            tool_calls: Vec::new(),
            usage: total_usage,
            finish_reason: None,
        },
        sources,
        tool_calls: tool_records,
    });
}

/// Map the platform selection capture result into the neutral AI outcome.
fn initial_capture_outcome() -> CaptureOutcome {
    match ansa_platform_api::selection::capture_selection() {
        ansa_platform_api::selection::SelectionOutcome::Captured { text, method } => {
            let method = match method {
                ansa_platform_api::selection::CaptureMethod::Accessibility => {
                    CaptureMethod::Accessibility
                }
                ansa_platform_api::selection::CaptureMethod::ClipboardFallback => {
                    CaptureMethod::ClipboardFallback
                }
                ansa_platform_api::selection::CaptureMethod::PrimarySelection => {
                    CaptureMethod::PrimarySelection
                }
            };
            CaptureOutcome::Captured { text, method }
        }
        ansa_platform_api::selection::SelectionOutcome::NothingSelected => {
            CaptureOutcome::NothingSelected
        }
        ansa_platform_api::selection::SelectionOutcome::SecureField => CaptureOutcome::SecureField,
        ansa_platform_api::selection::SelectionOutcome::Busy => CaptureOutcome::Busy,
        ansa_platform_api::selection::SelectionOutcome::Unsupported(reason) => {
            CaptureOutcome::Unsupported(reason)
        }
        ansa_platform_api::selection::SelectionOutcome::Failed(reason) => {
            CaptureOutcome::Failed(reason)
        }
    }
}

/// Quick Action worker: capture selection, prepare prompt, stream transform.
pub(crate) fn spawn_quick_action(
    config: AiConfig,
    action_id: String,
    data_dir: PathBuf,
    keys: BTreeMap<String, Option<String>>,
    wake: AppHandle<Launcher>,
) -> (Receiver<QaEvent>, Arc<AtomicBool>) {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = cancel.clone();
    std::thread::spawn(move || {
        let send = |event: QaEvent| -> bool {
            let ok = tx.send(event).is_ok();
            wake.wake();
            ok
        };
        let _ = data_dir;
        std::thread::sleep(Duration::from_millis(90));
        let outcome = quick_actions::capture_serialized(initial_capture_outcome);
        let text = match outcome {
            CaptureOutcome::Captured { text, .. } => text,
            other => {
                let message = match other {
                    CaptureOutcome::NothingSelected => {
                        "No text is selected in the foreground app".to_owned()
                    }
                    CaptureOutcome::SecureField => {
                        "Selection capture is disabled in password / secure fields".to_owned()
                    }
                    CaptureOutcome::Busy => {
                        "Another selection capture is already running".to_owned()
                    }
                    CaptureOutcome::Unsupported(reason) => {
                        format!("Selection capture is unavailable: {reason}")
                    }
                    CaptureOutcome::Failed(reason) => {
                        format!("Could not read the selection: {reason}")
                    }
                    CaptureOutcome::Captured { .. } => unreachable!(),
                };
                let _ = send(QaEvent::Error(message));
                return;
            }
        };
        if !send(QaEvent::Selection(text.clone())) {
            return;
        }
        if cancel_worker.load(Ordering::SeqCst) {
            let _ = send(QaEvent::Cancelled);
            return;
        }
        let run: QuickActionRun = match quick_actions::prepare_run(&config, &action_id, &text) {
            Ok(run) => run,
            Err(error) => {
                let _ = send(QaEvent::Error(error.to_string()));
                return;
            }
        };
        let Some((provider, model)) = config
            .resolve_model(&run.model)
            .map(|(p, m)| (p.clone(), m.clone()))
        else {
            let _ = send(QaEvent::Error("Quick Action model not found".to_owned()));
            return;
        };
        let key = keys.get(&provider.id).cloned().flatten();
        if provider.kind == ProviderKind::Cli {
            let result = cli::invoke_cli(
                &provider,
                &model,
                &run.prompt,
                run.system.as_deref(),
                &mut |line| {
                    if cancel_worker.load(Ordering::SeqCst) {
                        return false;
                    }
                    send(QaEvent::Delta(format!("{line}\n")))
                },
            );
            match result {
                Ok(reply) => {
                    let _ = send(QaEvent::Done {
                        content: reply.text,
                        usage: TokenUsage::default(),
                    });
                }
                Err(AiError::Cancelled) => {
                    let _ = send(QaEvent::Cancelled);
                }
                Err(error) => {
                    let _ = send(QaEvent::Error(error.to_string()));
                }
            }
            return;
        }
        if key.as_deref().unwrap_or("").is_empty() && !(provider.is_loopback()) {
            let _ = send(QaEvent::Error(format!(
                "{} has no API key. Add one in Settings → AI.",
                provider.name
            )));
            return;
        }
        let request = ProviderRequest {
            system: run.system.clone(),
            messages: vec![ProviderMessage::user(run.prompt.clone())],
            max_tokens: 2048,
            reasoning: run.reasoning,
            tools: Vec::new(),
        };
        let transport = ReqwestTransport;
        let result = provider::stream_completion(
            &transport,
            &provider,
            key.as_deref(),
            &model,
            &request,
            &mut |event| {
                if cancel_worker.load(Ordering::SeqCst) {
                    return false;
                }
                if let StreamEvent::TextDelta(delta) = event {
                    send(QaEvent::Delta(delta))
                } else {
                    true
                }
            },
        );
        match result {
            Ok(completion) => {
                let _ = send(QaEvent::Done {
                    content: completion.content,
                    usage: completion.usage,
                });
            }
            Err(AiError::Cancelled) => {
                let _ = send(QaEvent::Cancelled);
            }
            Err(error) => {
                let _ = send(QaEvent::Error(error.to_string()));
            }
        }
    });
    (rx, cancel)
}

/// Poll all AI workers. Returns (changed, active) where active means a timer
/// wake is needed for streaming output.
pub(crate) fn poll_ai(s: &mut Launcher, tx: &mut Tx) -> (bool, bool) {
    let mut changed = false;
    let mut active = false;

    // Quick AI worker events.
    let mut events = Vec::new();
    let mut disconnected = false;
    if let Some(rx) = s.ai.quick.stream.rx.as_ref() {
        loop {
            match rx.try_recv() {
                Ok(event) => events.push(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
    }
    if disconnected {
        s.ai.quick.stream.rx = None;
        s.ai.quick.stream.streaming = false;
        s.ai.quick.stream.status = None;
        changed = true;
    }
    for event in events {
        changed = true;
        apply_worker_event(s, event, true);
    }
    if s.ai.quick.stream.streaming {
        active = true;
    }

    // Chat window worker events.
    let mut events = Vec::new();
    let mut disconnected = false;
    if let Some(rx) = s.ai.chat.stream.rx.as_ref() {
        loop {
            match rx.try_recv() {
                Ok(event) => events.push(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
    }
    if disconnected {
        s.ai.chat.stream.rx = None;
        s.ai.chat.stream.streaming = false;
        s.ai.chat.stream.status = None;
        changed = true;
    }
    for event in events {
        changed = true;
        apply_worker_event(s, event, false);
    }
    if s.ai.chat.stream.streaming {
        active = true;
    }

    // Quick Actions worker events.
    let mut qa_events = Vec::new();
    let mut qa_disconnected = false;
    if let Some(rx) = s.ai.qa_rx.as_ref() {
        loop {
            match rx.try_recv() {
                Ok(event) => qa_events.push(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    qa_disconnected = true;
                    break;
                }
            }
        }
    }
    if qa_disconnected {
        s.ai.qa_rx = None;
    }
    for event in qa_events {
        changed = true;
        apply_qa_event(s, event);
    }
    if s.ai
        .qa_panel
        .as_ref()
        .is_some_and(|panel| panel.panel.streaming)
    {
        active = true;
    }

    // MCP worker events.
    let mut mcp_events = Vec::new();
    let mut mcp_disconnected = false;
    if let Some(rx) = s.ai.mcp_rx.as_ref() {
        loop {
            match rx.try_recv() {
                Ok(event) => mcp_events.push(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    mcp_disconnected = true;
                    break;
                }
            }
        }
    }
    if mcp_disconnected {
        s.ai.mcp_rx = None;
    }
    for event in mcp_events {
        changed = true;
        match event {
            McpUiEvent::Tested {
                server_id,
                tools,
                error,
            } => {
                if let Some(error) = error {
                    s.ai.mcp_status
                        .insert(server_id.clone(), format!("Test failed: {error}"));
                    s.ai.settings_error = Some(format!("MCP test failed: {error}"));
                } else {
                    let count = tools.len();
                    s.ai.mcp_status
                        .insert(server_id.clone(), format!("Connected · {count} tools"));
                    s.ai.mcp_tools.insert(server_id, tools);
                    s.ai.settings_notice = Some(format!("MCP connection OK · {count} tool(s)"));
                }
            }
            McpUiEvent::Started {
                server_id,
                tools,
                error,
            } => {
                if let Some(error) = error {
                    s.ai.mcp_status
                        .insert(server_id, format!("Start failed: {error}"));
                    s.ai.settings_error = Some(format!("MCP start failed: {error}"));
                } else {
                    let count = tools.len();
                    s.ai.mcp_status
                        .insert(server_id.clone(), format!("Running · {count} tools"));
                    s.ai.mcp_tools.insert(server_id, tools);
                }
            }
            McpUiEvent::OAuth { server_id, error } => {
                s.ai.oauth_pending = None;
                if let Some(error) = error {
                    s.ai.mcp_status
                        .insert(server_id, format!("OAuth failed: {error}"));
                    s.ai.settings_error = Some(format!("OAuth failed: {error}"));
                } else {
                    s.ai.mcp_status
                        .insert(server_id, "OAuth token stored".to_owned());
                    s.ai.settings_notice = Some("OAuth token stored in the vault".to_owned());
                }
            }
        }
    }

    // Model listing events.
    let mut list_events = Vec::new();
    let mut list_disconnected = false;
    if let Some(rx) = s.ai.list_rx.as_ref() {
        loop {
            match rx.try_recv() {
                Ok(event) => list_events.push(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    list_disconnected = true;
                    break;
                }
            }
        }
    }
    if list_disconnected {
        s.ai.list_rx = None;
    }
    for event in list_events {
        changed = true;
        match event {
            ListModelsEvent::Done {
                provider_id,
                result,
            } => {
                s.ai.list_pending = None;
                match result {
                    Ok(ids) => {
                        let mut added = 0;
                        if let Some(provider) =
                            s.ai.config
                                .providers
                                .iter_mut()
                                .find(|provider| provider.id == provider_id)
                        {
                            for id in ids {
                                if !provider.models.iter().any(|model| model.id == id) {
                                    provider
                                        .models
                                        .push(ModelConfig::new(&id, 128_000, 0.0, 0.0));
                                    added += 1;
                                }
                            }
                        }
                        let _ = s.ai_store_save();
                        s.ai.settings_notice = Some(format!("Listed models · {added} new"));
                    }
                    Err(error) => {
                        s.ai.settings_error = Some(format!("Model listing failed: {error}"))
                    }
                }
            }
        }
    }

    // Quick Action shortcut queue (serialized one at a time).
    let queued: Vec<String> =
        s.ai.qa_queue
            .lock()
            .map(|mut queue| queue.drain(..).collect())
            .unwrap_or_default();
    for action_id in queued {
        changed = true;
        if s.ai
            .qa_panel
            .as_ref()
            .is_some_and(|panel| panel.panel.streaming)
        {
            s.ai.notice = Some("A Quick Action is already running".to_owned());
        } else {
            s.ai_trigger_quick_action(&action_id, tx);
        }
    }

    (changed, active)
}

fn apply_worker_event(s: &mut Launcher, event: WorkerEvent, quick: bool) {
    match event {
        WorkerEvent::Text(delta) => {
            if quick {
                if let Some(last) = s.ai.quick.chat.messages.last_mut() {
                    last.content.push_str(&delta);
                }
                s.ai.quick.stream.status = Some("Writing reply…".to_owned());
            } else if let Some(chat) = s.ai_chat_selected_mut() {
                if let Some(last) = chat.messages.last_mut() {
                    last.content.push_str(&delta);
                }
            }
        }
        WorkerEvent::Reasoning(delta) => {
            if quick {
                if let Some(last) = s.ai.quick.chat.messages.last_mut() {
                    last.reasoning
                        .get_or_insert_with(String::new)
                        .push_str(&delta);
                }
            } else if let Some(chat) = s.ai_chat_selected_mut() {
                if let Some(last) = chat.messages.last_mut() {
                    last.reasoning
                        .get_or_insert_with(String::new)
                        .push_str(&delta);
                }
            }
        }
        WorkerEvent::Search(trace) => {
            let stream = if quick {
                &mut s.ai.quick.stream
            } else {
                &mut s.ai.chat.stream
            };
            stream.search_trace = Some(trace);
            stream.status = Some("Searched the web".to_owned());
        }
        WorkerEvent::Tool(record) => {
            if quick {
                if let Some(last) = s.ai.quick.chat.messages.last_mut() {
                    last.tool_calls.retain(|existing| existing.id != record.id);
                    last.tool_calls.push(record);
                }
                s.ai.quick.stream.status = Some("Running tools…".to_owned());
            } else {
                if let Some(last) = s
                    .ai_chat_selected_mut()
                    .and_then(|chat| chat.messages.last_mut())
                {
                    last.tool_calls.retain(|existing| existing.id != record.id);
                    last.tool_calls.push(record);
                }
                s.ai.chat.stream.status = Some("Running tools…".to_owned());
            }
        }
        WorkerEvent::Done {
            result,
            sources,
            tool_calls,
        } => {
            let (visible, suggestions) = split_suggestions(&result.content);
            let reasoning_opt = if result.reasoning.trim().is_empty() {
                None
            } else {
                Some(result.reasoning.clone())
            };
            if quick {
                if let Some(last) = s.ai.quick.chat.messages.last_mut() {
                    last.content = visible.clone();
                    if reasoning_opt.is_some() {
                        last.reasoning = reasoning_opt;
                    }
                    last.sources = sources;
                    last.tool_calls = tool_calls;
                    last.usage = Some(result.usage);
                    last.error = None;
                }
                s.ai.quick.chat.updated_at = now_ms();
                s.ai.quick.chat.refresh_title();
                s.ai.quick.suggestions = suggestions;
                s.ai.quick.suggestion_index = 0;
                s.ai.quick.stream.streaming = false;
                s.ai.quick.stream.rx = None;
                s.ai.quick.stream.cancel = None;
                s.ai.quick.stream.status = None;
                s.ai.quick.stream.pending_tools.clear();
                // Persist finished reply.
                let chat = s.ai.quick.chat.clone();
                if let Some(store) = s.ai.store.as_ref() {
                    let _ = store.save_chat(&s.ai.config, &chat);
                }
            } else {
                if let Some(chat) = s.ai_chat_selected_mut() {
                    if let Some(last) = chat.messages.last_mut() {
                        last.content = visible.clone();
                        if reasoning_opt.is_some() {
                            last.reasoning = reasoning_opt;
                        }
                        last.sources = sources;
                        last.tool_calls = tool_calls;
                        last.usage = Some(result.usage);
                        last.error = None;
                    }
                    chat.updated_at = now_ms();
                    chat.refresh_title();
                }
                s.ai.chat.suggestions = suggestions;
                s.ai.chat.stream.streaming = false;
                s.ai.chat.stream.rx = None;
                s.ai.chat.stream.cancel = None;
                s.ai.chat.stream.status = None;
                s.ai.chat.stream.pending_tools.clear();
                s.ai_save_selected_chat();
            }
        }
        WorkerEvent::Error(message) => {
            if quick {
                if let Some(last) = s.ai.quick.chat.messages.last_mut() {
                    if last.role == Role::Assistant {
                        last.error = Some(message.clone());
                    }
                }
                s.ai.quick.error = Some(message);
                s.ai.quick.stream.streaming = false;
                s.ai.quick.stream.rx = None;
                s.ai.quick.stream.cancel = None;
                s.ai.quick.stream.status = None;
                let chat = s.ai.quick.chat.clone();
                if let Some(store) = s.ai.store.as_ref() {
                    let _ = store.save_chat(&s.ai.config, &chat);
                }
            } else {
                if let Some(last) = s
                    .ai_chat_selected_mut()
                    .and_then(|chat| chat.messages.last_mut())
                {
                    last.error = Some(message.clone());
                }
                s.ai.chat.error = Some(message);
                s.ai.chat.stream.streaming = false;
                s.ai.chat.stream.rx = None;
                s.ai.chat.stream.cancel = None;
                s.ai.chat.stream.status = None;
                s.ai_save_selected_chat();
            }
        }
        WorkerEvent::Cancelled => {
            if quick {
                if let Some(last) = s.ai.quick.chat.messages.last_mut() {
                    if last.role == Role::Assistant && last.content.trim().is_empty() {
                        last.content = "(stopped)".to_owned();
                    }
                }
                s.ai.quick.notice = Some("Stopped".to_owned());
                s.ai.quick.stream.streaming = false;
                s.ai.quick.stream.rx = None;
                s.ai.quick.stream.cancel = None;
                s.ai.quick.stream.status = None;
                let chat = s.ai.quick.chat.clone();
                if let Some(store) = s.ai.store.as_ref() {
                    let _ = store.save_chat(&s.ai.config, &chat);
                }
            } else {
                s.ai.chat.notice = Some("Stopped".to_owned());
                s.ai.chat.stream.streaming = false;
                s.ai.chat.stream.rx = None;
                s.ai.chat.stream.cancel = None;
                s.ai.chat.stream.status = None;
                s.ai_save_selected_chat();
            }
        }
    }
}

fn apply_qa_event(s: &mut Launcher, event: QaEvent) {
    match event {
        QaEvent::Selection(text) => {
            if let Some(panel) = s.ai.qa_panel.as_mut() {
                panel.panel.selection = text;
                panel.panel.update("");
                panel.panel.notice = None;
            }
        }
        QaEvent::Delta(delta) => {
            if let Some(panel) = s.ai.qa_panel.as_mut() {
                let accumulated = format!("{}{}", panel.panel.result, delta);
                panel.panel.update(&accumulated);
            }
        }
        QaEvent::Done { content, usage } => {
            let _ = usage;
            let mut auto_replace = false;
            if let Some(panel) = s.ai.qa_panel.as_mut() {
                panel.panel.update(&content);
                panel.panel.finish();
                auto_replace = panel.panel.output_mode == QuickActionOutput::Replace
                    && panel.panel.error.is_none()
                    && panel.target.is_some()
                    && panel.panel.can_replace();
            }
            s.ai.qa_rx = None;
            s.ai.qa_cancel = None;
            if auto_replace {
                // Replace-mode actions (Fix Grammar) apply automatically; a
                // failed replacement falls back to the clipboard and keeps the
                // panel open with the explanation.
                s.ai_quick_action_replace();
            }
        }
        QaEvent::Error(message) => {
            if let Some(panel) = s.ai.qa_panel.as_mut() {
                panel.panel.fail(message);
            }
            s.ai.qa_rx = None;
            s.ai.qa_cancel = None;
        }
        QaEvent::Cancelled => {
            if let Some(panel) = s.ai.qa_panel.as_mut() {
                panel.panel.streaming = false;
                panel.panel.notice = Some("Cancelled".to_owned());
            }
            s.ai.qa_rx = None;
            s.ai.qa_cancel = None;
        }
    }
}

fn next_reasoning(effort: ReasoningEffort) -> ReasoningEffort {
    match effort {
        ReasoningEffort::Auto => ReasoningEffort::Off,
        ReasoningEffort::Off => ReasoningEffort::Low,
        ReasoningEffort::Low => ReasoningEffort::Medium,
        ReasoningEffort::Medium => ReasoningEffort::High,
        ReasoningEffort::High => ReasoningEffort::Auto,
    }
}

/// Quick AI menu rows for the current menu.
pub(crate) fn quick_menu_rows(s: &Launcher) -> Vec<QuickMenuRow> {
    let selected = s.ai.quick.menu_index;
    let row = |label: String, hint: String, enabled: bool| QuickMenuRow {
        label,
        hint,
        enabled,
        selected: false,
    };
    let mut rows = match s.ai.quick.menu {
        Some(QuickMenu::Actions) => {
            let streaming = s.ai.quick.stream.streaming;
            let has_reply =
                s.ai.quick
                    .chat
                    .messages
                    .iter()
                    .any(|m| m.role == Role::Assistant && !m.content.trim().is_empty());
            let mut rows = vec![
                row(
                    if streaming { "Stop" } else { "Send" }.to_owned(),
                    if streaming {
                        "cancel".to_owned()
                    } else {
                        "Enter".to_owned()
                    },
                    if streaming {
                        true
                    } else {
                        !s.query.text.trim().is_empty() || !s.ai.quick.attachments.is_empty()
                    },
                ),
                row(
                    "Continue".to_owned(),
                    "resume".to_owned(),
                    !streaming && has_reply,
                ),
                row("New chat".to_owned(), "Ctrl+N".to_owned(), !streaming),
                row(
                    "Regenerate".to_owned(),
                    "Ctrl+R".to_owned(),
                    !streaming && has_reply,
                ),
                row("Copy last".to_owned(), "Ctrl+Shift+C".to_owned(), has_reply),
                row(
                    "Remove attachments".to_owned(),
                    format!("{} attached", s.ai.quick.attachments.len()),
                    !s.ai.quick.attachments.is_empty(),
                ),
                row("Chat History".to_owned(), "window".to_owned(), true),
                row("Model switch".to_owned(), "Ctrl+P".to_owned(), true),
                row(
                    "Reasoning effort".to_owned(),
                    s.ai.quick.reasoning.label().to_owned(),
                    true,
                ),
                row("Attach Files…".to_owned(), "+".to_owned(), true),
                row(
                    format!(
                        "Web search: {}",
                        if s.ai.config.web_search { "On" } else { "Off" }
                    ),
                    "toggle".to_owned(),
                    true,
                ),
            ];
            if s.ai.config.mcp_enabled {
                let override_label = match s.ai.quick.chat.trust_override {
                    None => "Ask each chat",
                    Some(McpTrust::AlwaysAllow) => "Allow this chat",
                    Some(McpTrust::NeverAllow) => "Disable in this chat",
                    Some(McpTrust::AskEachChat) => "Ask each chat",
                };
                rows.push(row(
                    format!("MCP trust: {override_label}"),
                    "cycle".to_owned(),
                    true,
                ));
                for server in
                    s.ai.config
                        .mcp_servers
                        .iter()
                        .filter(|server| server.enabled)
                {
                    if let Some(tools) = s.ai.mcp_tools.get(&server.id) {
                        for tool in tools.iter().take(12) {
                            let allowed =
                                s.ai.quick.chat.selected_tools.get(&server.id).is_some_and(
                                    |names| names.iter().any(|name| name == &tool.name),
                                );
                            rows.push(row(
                                format!(
                                    "MCP @{}.{} · {}",
                                    server.handle,
                                    tool.name,
                                    if allowed {
                                        "allowed in chat"
                                    } else {
                                        "allow in chat"
                                    }
                                ),
                                if allowed {
                                    "on".to_owned()
                                } else {
                                    String::new()
                                },
                                true,
                            ));
                        }
                    } else {
                        rows.push(row(
                            format!(
                                "MCP @{}: Start/Test in Settings to list tools",
                                server.handle
                            ),
                            String::new(),
                            false,
                        ));
                    }
                }
            }
            rows
        }
        Some(QuickMenu::Model) => {
            s.ai.quick
                .models
                .iter()
                .map(|reference| {
                    let label =
                        s.ai.config
                            .resolve_model(reference)
                            .map(|(provider, model)| format!("{} · {}", provider.name, model.label))
                            .unwrap_or_else(|| {
                                format!("{} / {}", reference.provider_id, reference.model_id)
                            });
                    let current = s.ai.quick.chat.model.as_ref() == Some(reference);
                    QuickMenuRow {
                        label,
                        hint: if current {
                            "current".to_owned()
                        } else {
                            String::new()
                        },
                        enabled: true,
                        selected: false,
                    }
                })
                .collect()
        }
        Some(QuickMenu::Reasoning) => [
            ReasoningEffort::Auto,
            ReasoningEffort::Off,
            ReasoningEffort::Low,
            ReasoningEffort::Medium,
            ReasoningEffort::High,
        ]
        .into_iter()
        .map(|effort| QuickMenuRow {
            label: effort.label().to_owned(),
            hint: if s.ai.quick.reasoning == effort {
                "current".to_owned()
            } else {
                String::new()
            },
            enabled: true,
            selected: false,
        })
        .collect(),
        Some(QuickMenu::Plus) => vec![
            row("Attach Files…".to_owned(), "paste or drop".to_owned(), true),
            row(
                format!(
                    "Web search: {}",
                    if s.ai.config.web_search { "On" } else { "Off" }
                ),
                if s.ai.config.web_search {
                    "cited sources".to_owned()
                } else {
                    "off by default".to_owned()
                },
                true,
            ),
            row(
                format!("Remove attachments ({})", s.ai.quick.attachments.len()),
                "clear".to_owned(),
                !s.ai.quick.attachments.is_empty(),
            ),
        ],
        None => Vec::new(),
    };
    if let Some(index) = rows.get_mut(selected) {
        index.selected = true;
    }
    rows
}

/// Ensure the model list is populated before opening the model menu.
pub(crate) fn ensure_quick_models(s: &mut Launcher) {
    let models: Vec<ModelRef> = s
        .ai_available_models()
        .into_iter()
        .map(|(reference, _)| reference)
        .collect();
    let current_index =
        s.ai.quick
            .chat
            .model
            .as_ref()
            .and_then(|current| models.iter().position(|reference| reference == current))
            .unwrap_or(0);
    s.ai.quick.models = models;
    s.ai.quick.models_loaded = true;
    s.ai.quick.menu_index = current_index;
}

pub(crate) fn toggle_quick_menu(s: &mut Launcher, menu: Option<QuickMenu>) {
    if s.ai.quick.menu == menu {
        s.ai.quick.menu = None;
        s.ai.quick.menu_index = 0;
        return;
    }
    s.ai.quick.menu = menu;
    s.ai.quick.menu_index = 0;
    if menu == Some(QuickMenu::Model) {
        ensure_quick_models(s);
    }
}

pub(crate) fn move_quick_menu(s: &mut Launcher, delta: i32) {
    let len = quick_menu_rows(s).len();
    if len == 0 {
        return;
    }
    let current = s.ai.quick.menu_index.min(len - 1) as i32;
    let next = (current + delta).rem_euclid(len as i32);
    s.ai.quick.menu_index = next as usize;
}

/// Execute the selected row in the open Quick AI menu.
pub(crate) fn activate_quick_menu(s: &mut Launcher, tx: &mut Tx) {
    let Some(menu) = s.ai.quick.menu else {
        return;
    };
    let index = s.ai.quick.menu_index;
    match menu {
        QuickMenu::Model => {
            let Some(reference) = s.ai.quick.models.get(index).cloned() else {
                return;
            };
            s.ai.quick.chat.model = Some(reference);
            if !s.ai.quick.chat.is_empty() {
                let chat = s.ai.quick.chat.clone();
                let config = s.ai.config.clone();
                if let Some(store) = s.ai.store.as_ref() {
                    let _ = store.save_chat(&config, &chat);
                }
            }
            s.ai.quick.menu = None;
        }
        QuickMenu::Reasoning => {
            let effort = match index {
                0 => ReasoningEffort::Auto,
                1 => ReasoningEffort::Off,
                2 => ReasoningEffort::Low,
                3 => ReasoningEffort::Medium,
                _ => ReasoningEffort::High,
            };
            s.ai.quick.reasoning = effort;
            s.ai.quick.menu = None;
        }
        QuickMenu::Plus => {
            match index {
                0 => attach_files_dialog(s, tx),
                1 => {
                    s.ai_toggle_web_search();
                    s.ai.quick.notice = Some(format!(
                        "Web search {}",
                        if s.ai.config.web_search { "on" } else { "off" }
                    ));
                }
                2 => s.ai.quick.attachments.clear(),
                _ => {}
            }
            s.ai.quick.menu = None;
        }
        QuickMenu::Actions => {
            let rows = quick_menu_rows(s);
            if rows.get(index).is_some_and(|row| !row.enabled) {
                return;
            }
            let streaming = s.ai.quick.stream.streaming;
            let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
            let label = labels.get(index).copied().unwrap_or("");
            match label {
                "Stop" => {
                    s.ai.quick.stream.cancel();
                    s.ai.quick.notice = Some("Stopped".to_owned());
                }
                "Send" => {
                    s.ai.quick.menu = None;
                    s.ai_send_quick(tx);
                    return;
                }
                "Continue" => {
                    s.ai.quick.menu = None;
                    s.ai_continue_quick();
                    return;
                }
                "New chat" => {
                    s.ai.quick.menu = None;
                    s.ai_new_quick_chat();
                    return;
                }
                "Regenerate" => {
                    s.ai.quick.menu = None;
                    s.ai_regenerate_quick();
                    return;
                }
                "Copy last" => {
                    s.ai_copy_last();
                }
                "Remove attachments" => {
                    s.ai.quick.attachments.clear();
                }
                "Chat History" => {
                    s.ai.quick.menu = None;
                    s.ai.quick.open = false;
                    s.open_ai_chat(tx);
                    return;
                }
                "Model switch" => {
                    s.ai.quick.menu = Some(QuickMenu::Model);
                    ensure_quick_models(s);
                    return;
                }
                "Reasoning effort" => {
                    s.ai.quick.menu = Some(QuickMenu::Reasoning);
                    let index = [
                        ReasoningEffort::Auto,
                        ReasoningEffort::Off,
                        ReasoningEffort::Low,
                        ReasoningEffort::Medium,
                        ReasoningEffort::High,
                    ]
                    .iter()
                    .position(|effort| *effort == s.ai.quick.reasoning)
                    .unwrap_or(0);
                    s.ai.quick.menu_index = index;
                    return;
                }
                "Attach Files…" => {
                    attach_files_dialog(s, tx);
                }
                label if label.starts_with("Web search:") => {
                    s.ai_toggle_web_search();
                }
                label if label.starts_with("MCP trust:") => {
                    // Cycle per-chat trust override: Ask -> Allow this chat -> Disable in this chat.
                    let chat = &mut s.ai.quick.chat;
                    chat.trust_override = match chat.trust_override {
                        None | Some(McpTrust::AskEachChat) => Some(McpTrust::AlwaysAllow),
                        Some(McpTrust::AlwaysAllow) => Some(McpTrust::NeverAllow),
                        Some(McpTrust::NeverAllow) => None,
                    };
                    if !chat.is_empty() {
                        let chat_clone = chat.clone();
                        let config = s.ai.config.clone();
                        if let Some(store) = s.ai.store.as_ref() {
                            let _ = store.save_chat(&config, &chat_clone);
                        }
                    }
                }
                label if label.starts_with("MCP @") => {
                    if let Some((handle, rest)) = label.trim_start_matches("MCP @").split_once('.')
                    {
                        let tool_name = rest.split(" · ").next().unwrap_or("");
                        if let Some(server) =
                            s.ai.config
                                .mcp_servers
                                .iter()
                                .find(|server| server.handle.eq_ignore_ascii_case(handle))
                        {
                            let server_id = server.id.clone();
                            let chat = &mut s.ai.quick.chat;
                            let entry = chat.selected_tools.entry(server_id.clone()).or_default();
                            if let Some(position) = entry.iter().position(|name| name == tool_name)
                            {
                                entry.remove(position);
                            } else {
                                entry.push(tool_name.to_owned());
                            }
                            if entry.is_empty() {
                                chat.selected_tools.remove(&server_id);
                            }
                            if !chat.is_empty() {
                                let chat_clone = chat.clone();
                                let config = s.ai.config.clone();
                                if let Some(store) = s.ai.store.as_ref() {
                                    let _ = store.save_chat(&config, &chat_clone);
                                }
                            }
                        }
                    }
                }
                _ => {
                    let _ = streaming;
                }
            }
            s.ai.quick.menu = None;
        }
    }
}

pub(crate) fn attach_files_dialog(s: &mut Launcher, tx: &mut Tx) {
    let _ = s;
    let options = rune::FileDialogOptions {
        title: "Attach files".to_owned(),
        ..Default::default()
    };
    tx.open_files(options, |s: &mut Launcher, result, _tx| {
        if let Ok(Some(paths)) = result {
            s.ai_attach_paths(&paths);
        }
    });
}

/// Quick AI keyboard handling. Returns true when the event was consumed.
pub(crate) fn quick_ai_key(s: &mut Launcher, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if !s.ai.quick.open {
        return false;
    }
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    if let Some(menu) = s.ai.quick.menu {
        match &ev.key {
            rune::Key::Escape => {
                s.ai.quick.menu = None;
                return true;
            }
            rune::Key::Down | rune::Key::Tab if !ev.mods.shift => {
                move_quick_menu(s, 1);
                return true;
            }
            rune::Key::Up => {
                move_quick_menu(s, -1);
                return true;
            }
            rune::Key::Enter => {
                activate_quick_menu(s, tx);
                return true;
            }
            _ => {
                if menu == QuickMenu::Model
                    || menu == QuickMenu::Reasoning
                    || menu == QuickMenu::Plus
                {
                    s.ai.quick.menu = None;
                }
            }
        }
    }
    if ctrl {
        if let Some(lower) = key_char(&ev.key).map(|ch| ch.to_ascii_lowercase()) {
            if lower == 'k' {
                toggle_quick_menu(s, Some(QuickMenu::Actions));
                return true;
            }
            if lower == 'p' {
                toggle_quick_menu(s, Some(QuickMenu::Model));
                return true;
            }
            if lower == 'n' && !ev.mods.shift {
                s.ai_new_quick_chat();
                return true;
            }
            if lower == 'r' && !ev.mods.shift {
                s.ai_regenerate_quick();
                return true;
            }
            if lower == 'c' && ev.mods.shift {
                s.ai_copy_last();
                return true;
            }
            if lower == 'h' && ev.mods.shift {
                s.ai.quick.open = false;
                s.open_ai_chat(tx);
                return true;
            }
            if lower == 'v' && !ev.mods.shift {
                if s.ai_paste_attachment() {
                    return true;
                }
                return false;
            }
        }
    }
    match &ev.key {
        rune::Key::Escape => {
            s.close_quick_ai(tx);
            return true;
        }
        rune::Key::Tab if !ev.mods.shift => {
            // Auto-send the typed query on Tab.
            s.ai_send_quick(tx);
            return true;
        }
        rune::Key::Enter if !ev.mods.shift => {
            s.ai_send_quick(tx);
            return true;
        }
        rune::Key::Enter if ev.mods.shift => {
            // Shift+Enter inserts a newline into the message box.
            false
        }
        rune::Key::Down => {
            if !s.ai.quick.suggestions.is_empty() {
                let len = s.ai.quick.suggestions.len();
                s.ai.quick.suggestion_index = (s.ai.quick.suggestion_index + 1) % len;
                return true;
            }
            false
        }
        rune::Key::Up => {
            if !s.ai.quick.suggestions.is_empty() {
                let len = s.ai.quick.suggestions.len();
                s.ai.quick.suggestion_index = (s.ai.quick.suggestion_index + len - 1) % len;
                return true;
            }
            false
        }
        rune::Key::Text(text)
            if text.eq_ignore_ascii_case("+")
                && s.query.text.is_empty()
                && s.ai.quick.attachments.is_empty() =>
        {
            toggle_quick_menu(s, Some(QuickMenu::Plus));
            true
        }
        _ => false,
    }
}

/// Use a suggested reply / chip: fill the query and send.
pub(crate) fn quick_use_suggestion(s: &mut Launcher, index: usize, tx: &mut Tx) {
    let Some(text) = s.ai.quick.suggestions.get(index).cloned() else {
        return;
    };
    s.query = TextEdit::new(text);
    s.ai_send_quick(tx);
}

// --- AI Chat window specs & handlers -----------------------------------------

pub(crate) const AI_CHAT_WIDTH: f32 = 980.0;
pub(crate) const AI_CHAT_HEIGHT: f32 = 660.0;

pub(crate) fn ai_chat_spec() -> rune::SharedWindowSpec<Launcher> {
    let options = rune::WindowOptions::default()
        .visible(false)
        .resizable(true)
        .min_size((680.0, 440.0));
    rune::SharedWindowSpec::new(
        "ai-chat",
        "ansa ai",
        (AI_CHAT_WIDTH, AI_CHAT_HEIGHT),
        crate::views::ai::ai_chat_view,
    )
    .options(options)
    .centered()
    .keep_running()
    .on_key(ai_chat_on_key)
    .on_close(ai_chat_on_close)
    .poll(|s: &mut Launcher, _now: f64, tx: &mut Tx| {
        let (changed, active) = poll_ai(s, tx);
        if active {
            tx.wake_after(Duration::from_millis(33));
        }
        changed
    })
}

fn ai_chat_on_close(s: &mut Launcher, _tx: &mut Tx) {
    // Save streaming replies when the window closes.
    if s.ai.chat.stream.streaming {
        s.ai.chat.stream.cancel();
    }
    s.ai_save_selected_chat();
    s.ai.chat.open = false;
    s.ai.chat.last_closed_ms = Some(now_ms());
    s.ai.chat_window = None;
}

fn ai_chat_on_key(s: &mut Launcher, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if s.ai.chat.rename.is_some() {
        match &ev.key {
            rune::Key::Enter => {
                s.ai_confirm_rename();
                return true;
            }
            rune::Key::Escape => {
                s.ai.chat.rename = None;
                return true;
            }
            _ => return false,
        }
    }
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    if ctrl {
        if let Some(lower) = key_char(&ev.key).map(|ch| ch.to_ascii_lowercase()) {
            if lower == 'n' && !ev.mods.shift {
                s.ai_new_chat_window();
                return true;
            }
            if lower == 'k' {
                s.ai.chat.menu = Some(QuickMenu::Actions);
                s.ai.chat.menu_index = 0;
                return true;
            }
            if lower == 'p' && !ev.mods.shift {
                ensure_quick_models(s);
                s.ai.chat.menu = Some(QuickMenu::Model);
                s.ai.chat.menu_index = 0;
                return true;
            }
        }
    }
    if s.ai.chat.menu.is_some() {
        match &ev.key {
            rune::Key::Escape => {
                s.ai.chat.menu = None;
                return true;
            }
            rune::Key::Down => {
                s.ai.chat.menu_index += 1;
                return true;
            }
            rune::Key::Up => {
                s.ai.chat.menu_index = s.ai.chat.menu_index.saturating_sub(1);
                return true;
            }
            rune::Key::Enter => {
                let index = s.ai.chat.menu_index;
                s.ai.chat.menu = None;
                match index {
                    0 => s.ai_toggle_pin(),
                    1 => s.ai_begin_rename(),
                    2 => s.ai_copy_selected_chat(),
                    3 => s.ai_export_selected_chat(),
                    4 => s.ai_delete_selected_chat(),
                    _ => {}
                }
                return true;
            }
            _ => {
                s.ai.chat.menu = None;
            }
        }
    }
    match &ev.key {
        rune::Key::Enter if !ev.mods.shift => {
            if s.ai.chat.stream.streaming {
                s.ai.chat.stream.cancel();
                s.ai.chat.notice = Some("Stopped".to_owned());
            } else {
                s.ai_send_chat();
            }
            true
        }
        rune::Key::Escape => {
            if s.ai.chat.stream.streaming {
                s.ai.chat.stream.cancel();
                s.ai.chat.notice = Some("Stopped".to_owned());
                return true;
            }
            tx.close_window();
            true
        }
        _ => false,
    }
}

// --- Quick Action panel window ----------------------------------------------

pub(crate) const QA_PANEL_WIDTH: f32 = 580.0;
pub(crate) const QA_PANEL_HEIGHT: f32 = 400.0;

pub(crate) fn quick_action_spec() -> rune::SharedWindowSpec<Launcher> {
    let options = rune::WindowOptions::default()
        .visible(false)
        .resizable(true)
        .min_size((420.0, 280.0));
    rune::SharedWindowSpec::new(
        "quick-action",
        "ansa quick action",
        (QA_PANEL_WIDTH, QA_PANEL_HEIGHT),
        crate::views::ai::quick_action_view,
    )
    .options(options)
    .centered()
    .keep_running()
    .on_key(quick_action_on_key)
    .on_close(quick_action_on_close)
    .poll(|s: &mut Launcher, _now: f64, tx: &mut Tx| {
        let (changed, active) = poll_ai(s, tx);
        if active {
            tx.wake_after(Duration::from_millis(33));
        }
        changed
    })
}

fn quick_action_on_close(s: &mut Launcher, _tx: &mut Tx) {
    if let Some(cancel) = s.ai.qa_cancel.take() {
        cancel.store(true, Ordering::SeqCst);
    }
    s.ai.qa_panel = None;
    s.ai.qa_rx = None;
    s.ai.qa_window = None;
}

fn quick_action_on_key(s: &mut Launcher, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    match &ev.key {
        rune::Key::Escape => {
            let streaming =
                s.ai.qa_panel
                    .as_ref()
                    .is_some_and(|panel| panel.panel.streaming);
            if streaming {
                s.ai_cancel_quick_action();
            } else {
                s.ai_close_quick_action();
                tx.close_window();
            }
            true
        }
        rune::Key::Enter => {
            let replace = s.ai.qa_panel.as_ref().is_some_and(|panel| {
                panel.panel.can_replace() && !panel.panel.result.trim().is_empty()
            });
            if replace {
                s.ai_quick_action_replace();
            } else {
                s.ai_quick_action_copy();
            }
            true
        }
        rune::Key::Tab => {
            s.ai_quick_action_copy();
            true
        }
        _ if ctrl && key_char(&ev.key).is_some_and(|ch| ch.eq_ignore_ascii_case(&'c')) => {
            s.ai_quick_action_copy();
            true
        }
        _ if ctrl && key_char(&ev.key).is_some_and(|ch| ch.eq_ignore_ascii_case(&'r')) => {
            let text =
                s.ai.qa_panel
                    .as_ref()
                    .map(|panel| panel.panel.result.clone())
                    .unwrap_or_default();
            if !text.is_empty() {
                s.ai_quick_action_replace();
            }
            true
        }
        _ => false,
    }
}

use crate::features::run_insertion_paste;
