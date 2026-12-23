//! Quick Actions: built-in and custom text transforms over the current
//! selection, prompt management, diff highlighting and the preview panel state.

use crate::config::{
    AiConfig, BuiltinAction, ModelConfig, ModelRef, ProviderConfig, ProviderKind,
    QuickActionConfig, QuickActionOutput, QuickActionsConfig, ReasoningEffort, TranslateEngine,
};
use crate::error::{AiError, AiResult};

/// Maximum selection length accepted for a Quick Action.
pub const MAX_SELECTION_CHARS: usize = 50_000;

/// Default prompt for a built-in action.
pub fn default_prompt(builtin: BuiltinAction) -> &'static str {
    match builtin {
        BuiltinAction::FixGrammar => {
            "Fix grammar, spelling and punctuation in the text below. Preserve the meaning, tone, formatting and language. Return only the corrected text with no commentary.\n\n{text}"
        }
        BuiltinAction::Rewrite => {
            "Rewrite the text below to improve clarity, flow and concision. Keep the original meaning and language. Return only the rewritten text with no commentary.\n\n{text}"
        }
        BuiltinAction::Translate => {
            "Translate the text below into {target}. Preserve formatting and tone. Return only the translation with no commentary.\n\n{text}"
        }
        BuiltinAction::Summarize => {
            "Summarize the text below concisely, keeping the key facts and decisions. Return only the summary.\n\n{text}"
        }
    }
}

/// Built-in Quick Actions with their default prompts and output modes.
pub fn default_actions() -> Vec<QuickActionConfig> {
    let builtin = |id: &str,
                   name: &str,
                   icon: &str,
                   builtin: BuiltinAction,
                   output: QuickActionOutput,
                   shortcut: &str| QuickActionConfig {
        id: id.to_owned(),
        name: name.to_owned(),
        icon: icon.to_owned(),
        prompt: default_prompt(builtin).to_owned(),
        builtin: Some(builtin),
        enabled: true,
        model: None,
        reasoning_effort: None,
        shortcut: Some(shortcut.to_owned()),
        output,
    };
    vec![
        builtin(
            "fix-grammar",
            "Fix Grammar",
            "spellcheck",
            BuiltinAction::FixGrammar,
            QuickActionOutput::Replace,
            "Ctrl+Alt+G",
        ),
        builtin(
            "rewrite",
            "Rewrite",
            "edit",
            BuiltinAction::Rewrite,
            QuickActionOutput::Preview,
            "Ctrl+Alt+R",
        ),
        builtin(
            "translate",
            "Translate",
            "globe",
            BuiltinAction::Translate,
            QuickActionOutput::Preview,
            "Ctrl+Alt+T",
        ),
        builtin(
            "summarize",
            "Summarize",
            "list",
            BuiltinAction::Summarize,
            QuickActionOutput::Panel,
            "Ctrl+Alt+S",
        ),
    ]
}

/// Restore a built-in action's prompt to its default. Returns `false` for
/// custom actions.
pub fn restore_default_prompt(action: &mut QuickActionConfig) -> bool {
    match action.builtin {
        Some(builtin) => {
            action.prompt = default_prompt(builtin).to_owned();
            true
        }
        None => false,
    }
}

/// Whether the action's prompt differs from the built-in default.
pub fn prompt_is_modified(action: &QuickActionConfig) -> bool {
    action
        .builtin
        .is_some_and(|builtin| action.prompt != default_prompt(builtin))
}

/// Add a custom action.
pub fn new_custom_action(id: &str, name: &str, icon: &str, prompt: &str) -> QuickActionConfig {
    QuickActionConfig {
        id: id.to_owned(),
        name: name.to_owned(),
        icon: icon.to_owned(),
        prompt: prompt.to_owned(),
        builtin: None,
        enabled: true,
        model: None,
        reasoning_effort: None,
        shortcut: None,
        output: QuickActionOutput::Preview,
    }
}

/// Validate the Quick Actions configuration.
pub fn validate_quick_actions(config: &QuickActionsConfig) -> AiResult<()> {
    if config.actions.len() > crate::config::MAX_QUICK_ACTIONS {
        return Err(AiError::InvalidConfig("too many Quick Actions".to_owned()));
    }
    if config.translate_target.trim().is_empty() || config.translate_target.chars().count() > 60 {
        return Err(AiError::InvalidConfig(
            "translate target language must be 1..=60 characters".to_owned(),
        ));
    }
    let mut ids = Vec::new();
    let mut shortcuts = Vec::new();
    for action in &config.actions {
        if !crate::config::is_slug(&action.id, 48) {
            return Err(AiError::InvalidConfig(format!(
                "Quick Action id {:?} is invalid",
                action.id
            )));
        }
        if ids.contains(&action.id) {
            return Err(AiError::InvalidConfig(format!(
                "duplicate Quick Action id {:?}",
                action.id
            )));
        }
        if action.name.trim().is_empty() || action.name.chars().count() > 60 {
            return Err(AiError::InvalidConfig(format!(
                "Quick Action {:?} needs a name of at most 60 characters",
                action.id
            )));
        }
        if action.prompt.trim().is_empty() || action.prompt.chars().count() > 8000 {
            return Err(AiError::InvalidConfig(format!(
                "Quick Action {:?} needs a prompt (up to 8000 characters)",
                action.id
            )));
        }
        if action.icon.chars().count() > 32 {
            return Err(AiError::InvalidConfig(format!(
                "Quick Action {:?} icon name is too long",
                action.id
            )));
        }
        if let Some(shortcut) = &action.shortcut
            && !shortcut.trim().is_empty()
        {
            validate_shortcut(shortcut).map_err(|error| {
                AiError::InvalidConfig(format!("Quick Action {:?}: {error}", action.id))
            })?;
            let canonical = shortcut.to_ascii_lowercase();
            if shortcuts.contains(&canonical) {
                return Err(AiError::InvalidConfig(format!(
                    "Quick Action shortcut {shortcut:?} is assigned twice"
                )));
            }
            shortcuts.push(canonical);
        }
        ids.push(action.id.clone());
    }
    Ok(())
}

/// Validate a shortcut grammar (modifiers + key), mirroring the launcher's
/// hotkey grammar.
pub fn validate_shortcut(shortcut: &str) -> Result<(), String> {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("shortcut must be 1..=64 bytes".to_owned());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("shortcut contains control characters".to_owned());
    }
    let parts: Vec<&str> = trimmed.split('+').collect();
    if parts.len() < 2 || parts.len() > 5 {
        return Err("shortcut needs modifiers plus a key".to_owned());
    }
    let (key, modifiers) = parts.split_last().unwrap();
    if key.is_empty() {
        return Err("shortcut key is empty".to_owned());
    }
    if matches!(
        key.to_ascii_lowercase().as_str(),
        "ctrl"
            | "lctrl"
            | "rctrl"
            | "control"
            | "cmd"
            | "alt"
            | "lalt"
            | "ralt"
            | "option"
            | "shift"
            | "lshift"
            | "rshift"
            | "super"
            | "lsuper"
            | "rsuper"
            | "win"
    ) {
        return Err("shortcut key must not be a modifier".to_owned());
    }
    let mut seen = Vec::new();
    for modifier in modifiers {
        let lower = modifier.to_ascii_lowercase();
        let normalized = match lower.as_str() {
            "ctrl" | "lctrl" | "rctrl" | "control" | "cmd" => "ctrl",
            "alt" | "lalt" | "ralt" | "option" => "alt",
            "shift" | "lshift" | "rshift" => "shift",
            "super" | "lsuper" | "rsuper" | "win" => "super",
            _ => return Err(format!("unknown modifier {modifier:?}")),
        };
        if seen.contains(&normalized) {
            return Err("shortcut repeats a modifier".to_owned());
        }
        seen.push(normalized);
    }
    Ok(())
}

/// Select the model for an action: per-action model, then shared Quick Action
/// model, then action-specific default from `AiConfig`.
pub fn resolve_action_model<'a>(
    config: &'a AiConfig,
    action: &QuickActionConfig,
) -> Option<(&'a ProviderConfig, &'a ModelConfig)> {
    let enabled = |reference: &ModelRef| -> Option<(&'a ProviderConfig, &'a ModelConfig)> {
        let (provider, model) = config.resolve_model(reference)?;
        (provider.enabled && model.enabled).then_some((provider, model))
    };
    if let Some((provider, model)) = action.model.as_ref().and_then(enabled) {
        return Some((provider, model));
    }
    if action.builtin == Some(BuiltinAction::Translate)
        && config.quick_actions.translate_engine == TranslateEngine::LocalOllama
        && let Some(local) = config
            .providers
            .iter()
            .filter(|provider| provider.kind == ProviderKind::Ollama && provider.enabled)
            .flat_map(|provider| {
                provider
                    .models
                    .iter()
                    .filter(|model| model.enabled)
                    .map(move |model| (provider, model))
            })
            .next()
    {
        return Some(local);
    }
    if let Some((provider, model)) = config.quick_actions.shared_model.as_ref().and_then(enabled) {
        return Some((provider, model));
    }
    let action_key = format!("quick-action:{}", action.id);
    if let Some((provider, model)) = config.model_for_action(&action_key) {
        return Some((provider, model));
    }
    config.effective_default_model()
}

/// Reasoning effort for an action: per-action override, then shared.
pub fn action_reasoning(config: &AiConfig, action: &QuickActionConfig) -> ReasoningEffort {
    action
        .reasoning_effort
        .unwrap_or(config.quick_actions.reasoning_effort)
}

/// Fill a prompt template with the selection and target language.
pub fn render_action_prompt(
    config: &AiConfig,
    action: &QuickActionConfig,
    selection: &str,
) -> String {
    let template = action.prompt.trim();
    let target = config.quick_actions.translate_target.trim();
    if template.contains("{text}") || template.contains("{{text}}") {
        template
            .replace("{{text}}", selection)
            .replace("{text}", selection)
            .replace("{target}", target)
    } else {
        format!("{template}\n\n{selection}")
    }
}

/// A fully prepared Quick Action run.
#[derive(Clone, Debug)]
pub struct QuickActionRun {
    pub action_id: String,
    pub action_name: String,
    pub output: QuickActionOutput,
    pub model: ModelRef,
    pub reasoning: ReasoningEffort,
    pub prompt: String,
    pub system: Option<String>,
    pub selection: String,
}

/// Validate a selection and prepare a run. Refuses while Quick Actions or AI
/// is disabled.
pub fn prepare_run(
    config: &AiConfig,
    action_id: &str,
    selection: &str,
) -> AiResult<QuickActionRun> {
    if !config.enabled {
        return Err(AiError::Disabled);
    }
    if !config.quick_actions.enabled {
        return Err(AiError::Unsupported(
            "Quick Actions are off; enable them in Settings → Quick Actions".to_owned(),
        ));
    }
    let action = config
        .quick_actions
        .actions
        .iter()
        .find(|action| action.id == action_id && action.enabled)
        .ok_or_else(|| AiError::NotFound(format!("Quick Action {action_id:?}")))?;
    if selection.trim().is_empty() {
        return Err(AiError::Unsupported(
            "No text is selected in the foreground app".to_owned(),
        ));
    }
    if selection.chars().count() > MAX_SELECTION_CHARS {
        return Err(AiError::Limit(format!(
            "selection exceeds {MAX_SELECTION_CHARS} characters"
        )));
    }
    let (provider, model) = resolve_action_model(config, action).ok_or_else(|| {
        AiError::InvalidConfig("no enabled AI model is available for Quick Actions".to_owned())
    })?;
    if action.builtin == Some(BuiltinAction::Translate)
        && config.quick_actions.translate_engine == TranslateEngine::LocalOllama
        && provider.kind != ProviderKind::Ollama
    {
        return Err(AiError::InvalidConfig(
            "Translate is set to the local Ollama engine but no local Ollama model is enabled"
                .to_owned(),
        ));
    }
    let prompt = render_action_prompt(config, action, selection);
    let system = config.system_prompt();
    Ok(QuickActionRun {
        action_id: action.id.clone(),
        action_name: action.name.clone(),
        output: action.output,
        model: ModelRef::new(&provider.id, &model.id),
        reasoning: action_reasoning(config, action),
        prompt,
        system,
        selection: selection.to_owned(),
    })
}

// --- Diff highlighting -------------------------------------------------------

/// One diff segment between original and transformed text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffSegment {
    Equal(String),
    Delete(String),
    Insert(String),
}

fn diff_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut in_space = None;
    for (index, ch) in text.char_indices() {
        let space = ch.is_whitespace();
        if let Some(previous) = in_space
            && previous != space
        {
            tokens.push(&text[start..index]);
            start = index;
        }
        in_space = Some(space);
    }
    if start < text.len() {
        tokens.push(&text[start..]);
    }
    tokens
}

/// Word-level diff for the preview panel (LCS on tokens; bounded for huge
/// inputs where a coarse replace diff is returned).
pub fn word_diff(old: &str, new: &str) -> Vec<DiffSegment> {
    let a = diff_tokens(old);
    let b = diff_tokens(new);
    if a == b {
        return if old.is_empty() {
            Vec::new()
        } else {
            vec![DiffSegment::Equal(old.to_owned())]
        };
    }
    if a.len() > 800 || b.len() > 800 {
        return vec![
            DiffSegment::Delete(old.to_owned()),
            DiffSegment::Insert(new.to_owned()),
        ];
    }
    let n = a.len();
    let m = b.len();
    let mut table = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i][j] = if a[i] == b[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut segments = Vec::new();
    let mut push = |kind: u8, text: &str| {
        if text.is_empty() {
            return;
        }
        let is_equal = kind == 0;
        let is_delete = kind == 1;
        match segments.last_mut() {
            Some(DiffSegment::Equal(last)) if is_equal => last.push_str(text),
            Some(DiffSegment::Delete(last)) if is_delete => last.push_str(text),
            Some(DiffSegment::Insert(last)) if !is_equal && !is_delete => last.push_str(text),
            _ => segments.push(if is_equal {
                DiffSegment::Equal(text.to_owned())
            } else if is_delete {
                DiffSegment::Delete(text.to_owned())
            } else {
                DiffSegment::Insert(text.to_owned())
            }),
        }
    };
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            push(0, a[i]);
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            push(1, a[i]);
            i += 1;
        } else {
            push(2, b[j]);
            j += 1;
        }
    }
    while i < n {
        push(1, a[i]);
        i += 1;
    }
    while j < m {
        push(2, b[j]);
        j += 1;
    }
    segments
}

// --- Replace with clipboard fallback ----------------------------------------

/// Result of applying a Quick Action replacement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplaceOutcome {
    pub replaced: bool,
    pub copied_to_clipboard: bool,
    pub message: String,
}

/// Apply replacement; if it fails, copy the transformed text to the clipboard
/// and explain the fallback in the panel.
pub fn finish_replace(
    replace_result: Result<(), String>,
    text: &str,
    copy: impl FnOnce(&str) -> Result<(), String>,
) -> ReplaceOutcome {
    match replace_result {
        Ok(()) => ReplaceOutcome {
            replaced: true,
            copied_to_clipboard: false,
            message: "Replaced selection".to_owned(),
        },
        Err(error) => match copy(text) {
            Ok(()) => ReplaceOutcome {
                replaced: false,
                copied_to_clipboard: true,
                message: format!(
                    "Could not replace ({error}). Copied result to clipboard instead."
                ),
            },
            Err(copy_error) => ReplaceOutcome {
                replaced: false,
                copied_to_clipboard: false,
                message: format!(
                    "Could not replace ({error}) or copy to clipboard ({copy_error})."
                ),
            },
        },
    }
}

// --- Selection capture ------------------------------------------------------

/// How a selection was captured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMethod {
    Accessibility,
    ClipboardFallback,
    PrimarySelection,
}

/// Outcome of capturing the foreground app's selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionOutcome {
    Captured { text: String, method: CaptureMethod },
    NothingSelected,
    SecureField,
    Busy,
    Unsupported(String),
    Failed(String),
}

impl SelectionOutcome {
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Captured { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn error_message(&self) -> Option<String> {
        match self {
            Self::Captured { .. } => None,
            Self::NothingSelected => Some("No text is selected".to_owned()),
            Self::SecureField => {
                Some("Selection capture is disabled in password/secure fields".to_owned())
            }
            Self::Busy => Some("Another Quick Action is already running".to_owned()),
            Self::Unsupported(reason) => {
                Some(format!("Selection capture is unavailable: {reason}"))
            }
            Self::Failed(reason) => Some(format!("Could not read the selection: {reason}")),
        }
    }
}

static CAPTURE_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Serialize selection capture so only one Quick Action executes at a time.
/// Concurrent callers receive [`SelectionOutcome::Busy`].
pub fn capture_serialized(capture: impl FnOnce() -> SelectionOutcome) -> SelectionOutcome {
    use std::sync::atomic::Ordering;
    if CAPTURE_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return SelectionOutcome::Busy;
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            CAPTURE_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _reset = Reset;
    capture()
}

// --- Floating preview panel state -------------------------------------------

/// State rendered by the Quick Action preview panel.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickActionPanel {
    pub action_id: String,
    pub action_name: String,
    pub output_mode: QuickActionOutput,
    pub selection: String,
    pub result: String,
    pub diff: Vec<DiffSegment>,
    pub streaming: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub copied: bool,
    pub replaced: bool,
}

impl QuickActionPanel {
    pub fn new(
        action_id: &str,
        action_name: &str,
        output_mode: QuickActionOutput,
        selection: &str,
    ) -> Self {
        Self {
            action_id: action_id.to_owned(),
            action_name: action_name.to_owned(),
            output_mode,
            selection: selection.to_owned(),
            result: String::new(),
            diff: Vec::new(),
            streaming: true,
            error: None,
            notice: None,
            copied: false,
            replaced: false,
        }
    }

    pub fn update(&mut self, accumulated: &str) {
        self.result = accumulated.to_owned();
        self.diff = word_diff(&self.selection, &self.result);
    }

    pub fn finish(&mut self) {
        self.streaming = false;
        self.diff = word_diff(&self.selection, &self.result);
    }

    pub fn fail(&mut self, message: String) {
        self.streaming = false;
        self.error = Some(message);
    }

    pub fn can_replace(&self) -> bool {
        self.output_mode == QuickActionOutput::Replace && !self.streaming && self.error.is_none()
    }

    pub fn apply_replace_outcome(&mut self, outcome: ReplaceOutcome) {
        self.replaced = outcome.replaced;
        self.copied = outcome.copied_to_clipboard;
        self.notice = Some(outcome.message);
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::config::ProviderConfig;

    fn config_with_model() -> AiConfig {
        let mut config = AiConfig::default();
        config.enabled = true;
        let mut provider = ProviderConfig::preset(ProviderKind::OpenAi);
        provider.enabled = true;
        config.providers = vec![provider];
        config.default_model = Some(ModelRef::new("openai", "gpt-4.1"));
        config.quick_actions.enabled = true;
        config
    }

    #[test]
    fn defaults_cover_builtin_actions_and_outputs() {
        let actions = default_actions();
        assert_eq!(actions.len(), 4);
        let by_id = |id: &str| actions.iter().find(|action| action.id == id).unwrap();
        assert_eq!(by_id("fix-grammar").output, QuickActionOutput::Replace);
        assert_eq!(by_id("rewrite").output, QuickActionOutput::Preview);
        assert_eq!(by_id("translate").output, QuickActionOutput::Preview);
        assert_eq!(by_id("summarize").output, QuickActionOutput::Panel);
        let config = AiConfig::default();
        assert!(!config.quick_actions.enabled);
        assert!(validate_quick_actions(&config.quick_actions).is_ok());
    }

    #[test]
    fn prompts_are_editable_and_restorable() {
        let mut action = default_actions().into_iter().next().unwrap();
        let default = action.prompt.clone();
        action.prompt = "Custom grammar prompt {text}".to_owned();
        assert!(prompt_is_modified(&action));
        assert!(restore_default_prompt(&mut action));
        assert_eq!(action.prompt, default);
        assert!(!prompt_is_modified(&action));
        let mut custom = new_custom_action(
            "make-tweet",
            "Make Tweet",
            "edit",
            "Turn into a tweet: {text}",
        );
        assert!(!restore_default_prompt(&mut custom));
        let mut config = config_with_model();
        config.quick_actions.actions.push(custom);
        assert!(validate_quick_actions(&config.quick_actions).is_ok());
        config
            .quick_actions
            .actions
            .push(new_custom_action("make-tweet", "Dup", "edit", "x"));
        assert!(validate_quick_actions(&config.quick_actions).is_err());
    }

    #[test]
    fn validation_rejects_duplicate_shortcuts_and_bad_ids() {
        let mut config = QuickActionsConfig::default();
        config.actions[1].shortcut = config.actions[0].shortcut.clone();
        assert!(validate_quick_actions(&config).is_err());
        let mut config = QuickActionsConfig::default();
        config.actions[0].shortcut = Some("Ctrl+Alt".to_owned());
        assert!(validate_quick_actions(&config).is_err());
        assert!(validate_shortcut("Ctrl+Shift+G").is_ok());
        assert!(validate_shortcut("Ctrl+Ctrl+G").is_err());
        assert!(validate_shortcut("G").is_err());
    }

    #[test]
    fn prepare_run_refuses_while_disabled_or_empty() {
        let mut config = config_with_model();
        config.quick_actions.enabled = false;
        assert!(prepare_run(&config, "fix-grammar", "hello").is_err());
        config.quick_actions.enabled = true;
        assert!(prepare_run(&config, "fix-grammar", "   ").is_err());
        let run = prepare_run(&config, "fix-grammar", "helo wrld").unwrap();
        assert_eq!(run.model.provider_id, "openai");
        assert!(run.prompt.contains("helo wrld"));
        assert!(run.prompt.starts_with("Fix grammar"));
        let run = prepare_run(&config, "translate", "bonjour").unwrap();
        assert!(run.prompt.contains("English"));
        assert!(!run.prompt.contains("{target}"));
        config.quick_actions.translate_target = "German".to_owned();
        let run = prepare_run(&config, "translate", "hello").unwrap();
        assert!(run.prompt.contains("German"));
    }

    #[test]
    fn per_action_model_and_reasoning_override_shared() {
        let mut config = config_with_model();
        let mut local = ProviderConfig::preset(ProviderKind::Ollama);
        local.enabled = true;
        config.providers.push(local);
        config.quick_actions.shared_model = Some(ModelRef::new("openai", "gpt-4.1"));
        config.quick_actions.reasoning_effort = ReasoningEffort::Low;
        let mut action = default_actions()
            .into_iter()
            .find(|a| a.id == "rewrite")
            .unwrap();
        action.model = Some(ModelRef::new("ollama", "llama3.2"));
        action.reasoning_effort = Some(ReasoningEffort::High);
        let (provider, model) = resolve_action_model(&config, &action).unwrap();
        assert_eq!(provider.id, "ollama");
        assert_eq!(model.id, "llama3.2");
        assert_eq!(action_reasoning(&config, &action), ReasoningEffort::High);
        let mut translate = config
            .quick_actions
            .actions
            .iter()
            .find(|a| a.id == "translate")
            .unwrap()
            .clone();
        let (provider, _) = resolve_action_model(&config, &translate).unwrap();
        assert_eq!(provider.id, "openai");
        config.quick_actions.translate_engine = TranslateEngine::LocalOllama;
        let (provider, _) = resolve_action_model(&config, &translate).unwrap();
        assert_eq!(provider.kind, ProviderKind::Ollama);
        translate.model = Some(ModelRef::new("openai", "gpt-4.1"));
        let (provider, _) = resolve_action_model(&config, &translate).unwrap();
        assert_eq!(provider.id, "openai");
    }

    #[test]
    fn word_diff_highlights_changes() {
        let diff = word_diff("hello wrld today", "hello world today");
        assert!(
            diff.iter()
                .any(|segment| matches!(segment, DiffSegment::Delete(text) if text == "wrld"))
        );
        assert!(
            diff.iter()
                .any(|segment| matches!(segment, DiffSegment::Insert(text) if text == "world"))
        );
        assert!(
            diff.iter().any(
                |segment| matches!(segment, DiffSegment::Equal(text) if text.contains("hello"))
            )
        );
        assert_eq!(
            word_diff("same", "same"),
            vec![DiffSegment::Equal("same".to_owned())]
        );
    }

    #[test]
    fn replace_failure_falls_back_to_clipboard() {
        use std::cell::RefCell;
        let copied = RefCell::new(String::new());
        let outcome = finish_replace(Err("no editable focus".to_owned()), "fixed text", |text| {
            *copied.borrow_mut() = text.to_owned();
            Ok(())
        });
        assert!(!outcome.replaced);
        assert!(outcome.copied_to_clipboard);
        assert!(outcome.message.contains("Copied"));
        assert_eq!(copied.borrow().as_str(), "fixed text");
        let outcome = finish_replace(Ok(()), "fixed text", |_| panic!("must not copy on success"));
        assert!(outcome.replaced);
        assert!(!outcome.copied_to_clipboard);
        let outcome = finish_replace(Err("nope".to_owned()), "x", |_| {
            Err("clipboard busy".to_owned())
        });
        assert!(!outcome.copied_to_clipboard);
        assert!(outcome.message.contains("clipboard busy"));
    }

    #[test]
    fn capture_gate_is_serialized() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let entered = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let entered_clone = entered.clone();
        let release_clone = release.clone();
        let handle = std::thread::spawn(move || {
            capture_serialized(|| {
                entered_clone.store(true, Ordering::SeqCst);
                while !release_clone.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                SelectionOutcome::Captured {
                    text: "first".to_owned(),
                    method: CaptureMethod::Accessibility,
                }
            })
        });
        while !entered.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let second = capture_serialized(|| SelectionOutcome::NothingSelected);
        assert_eq!(second, SelectionOutcome::Busy);
        release.store(true, Ordering::SeqCst);
        let first = handle.join().unwrap();
        assert_eq!(first.text(), Some("first"));
        // Gate is released afterwards.
        let third = capture_serialized(|| SelectionOutcome::NothingSelected);
        assert_eq!(third, SelectionOutcome::NothingSelected);
    }

    #[test]
    fn panel_tracks_streaming_diff_and_replace_outcome() {
        let mut panel = QuickActionPanel::new(
            "fix-grammar",
            "Fix Grammar",
            QuickActionOutput::Replace,
            "helo",
        );
        assert!(panel.streaming);
        assert!(!panel.can_replace());
        panel.update("hello");
        panel.finish();
        assert!(!panel.streaming);
        assert!(panel.can_replace());
        assert!(
            panel
                .diff
                .iter()
                .any(|segment| matches!(segment, DiffSegment::Insert(_)))
        );
        panel.apply_replace_outcome(ReplaceOutcome {
            replaced: false,
            copied_to_clipboard: true,
            message: "Copied".to_owned(),
        });
        assert!(panel.copied);
        assert!(!panel.replaced);
        assert_eq!(panel.notice.as_deref(), Some("Copied"));
    }
}
