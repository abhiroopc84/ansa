//! Chat model, history grouping, retention and context/cost metering.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::{AiConfig, ModelRef, ReopenRecent, RetentionPreset};
use crate::markdown::render_markdown_text;

/// Who authored a chat message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

/// Attachment metadata persisted with a message (bytes are never stored).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub kind: String,
    pub size_bytes: u64,
}

/// A cited web source attached to an assistant reply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceCitation {
    pub index: u32,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub snippet: String,
}

/// Lifecycle of one MCP/API tool call shown inline in the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    PendingApproval,
    Running,
    Succeeded,
    Failed,
    Denied,
}

/// Inline tool-call record rendered as a row with spinner/approval/failure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallRecord {
    pub id: String,
    pub server: String,
    pub tool: String,
    #[serde(default)]
    pub arguments: String,
    pub status: ToolCallStatus,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

/// Token usage reported by a provider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

impl TokenUsage {
    pub fn total(self) -> u64 {
        self.prompt_tokens + self.completion_tokens
    }
}

/// One chat message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub role: Role,
    pub content: String,
    #[serde(default)]
    pub reasoning: Option<String>,
    pub created_at: u64,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub attachments: Vec<AttachmentMeta>,
    #[serde(default)]
    pub sources: Vec<SourceCitation>,
    #[serde(default)]
    pub tool_calls: Vec<ToolCallRecord>,
    #[serde(default)]
    pub usage: Option<TokenUsage>,
    #[serde(default)]
    pub error: Option<String>,
}

impl Message {
    pub fn user(id: impl Into<String>, content: impl Into<String>, created_at: u64) -> Self {
        Self {
            id: id.into(),
            role: Role::User,
            content: content.into(),
            reasoning: None,
            created_at,
            model: None,
            attachments: Vec::new(),
            sources: Vec::new(),
            tool_calls: Vec::new(),
            usage: None,
            error: None,
        }
    }

    pub fn assistant(id: impl Into<String>, created_at: u64) -> Self {
        Self {
            id: id.into(),
            role: Role::Assistant,
            content: String::new(),
            reasoning: None,
            created_at,
            model: None,
            attachments: Vec::new(),
            sources: Vec::new(),
            tool_calls: Vec::new(),
            usage: None,
            error: None,
        }
    }
}

/// A persisted conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub model: Option<ModelRef>,
    #[serde(default)]
    pub messages: Vec<Message>,
    /// Per-chat MCP tool selection: server id -> tool names (empty = none).
    #[serde(default)]
    pub selected_tools: BTreeMap<String, Vec<String>>,
    /// One-shot trust override decided for this chat ("ask"/"allow"/"deny").
    #[serde(default)]
    pub trust_override: Option<crate::config::McpTrust>,
}

impl Chat {
    pub fn new(id: impl Into<String>, now_ms: u64) -> Self {
        Self {
            id: id.into(),
            title: "New chat".to_owned(),
            created_at: now_ms,
            updated_at: now_ms,
            pinned: false,
            model: None,
            messages: Vec::new(),
            selected_tools: BTreeMap::new(),
            trust_override: None,
        }
    }

    /// A chat with no real content is never persisted.
    pub fn is_empty(&self) -> bool {
        self.messages.iter().all(|message| {
            message.content.trim().is_empty()
                && message.attachments.is_empty()
                && message.tool_calls.is_empty()
        })
    }

    /// Derive a title from the first user message when still untitled.
    pub fn refresh_title(&mut self) {
        if self.title != "New chat" && !self.title.trim().is_empty() {
            return;
        }
        if let Some(first) = self
            .messages
            .iter()
            .find(|message| message.role == Role::User && !message.content.trim().is_empty())
        {
            self.title = title_from_prompt(&first.content);
        }
    }

    /// Rename the chat. Blank names are refused.
    pub fn rename(&mut self, title: &str) -> bool {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return false;
        }
        self.title = trimmed.chars().take(120).collect();
        true
    }

    /// Toggle pin state.
    pub fn toggle_pin(&mut self) -> bool {
        self.pinned = !self.pinned;
        self.pinned
    }

    /// Plain-text transcript, used by Copy.
    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        for message in &self.messages {
            let who = match message.role {
                Role::User => "You",
                Role::Assistant => "Assistant",
            };
            out.push_str(who);
            out.push_str(":\n");
            out.push_str(&message.content);
            out.push_str("\n\n");
        }
        out
    }

    /// Markdown export, including titles, model and cited sources.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("# ");
        out.push_str(&self.title);
        out.push_str("\n\n");
        if let Some(model) = &self.model {
            out.push_str(&format!(
                "Model: {}/{}\n\n",
                model.provider_id, model.model_id
            ));
        }
        for message in &self.messages {
            match message.role {
                Role::User => {
                    out.push_str("## You\n\n");
                    out.push_str(&message.content);
                    out.push('\n');
                    for attachment in &message.attachments {
                        out.push_str(&format!(
                            "- Attachment: {} ({})\n",
                            attachment.name, attachment.mime
                        ));
                    }
                    out.push('\n');
                }
                Role::Assistant => {
                    out.push_str("## Assistant\n\n");
                    out.push_str(&render_markdown_text(&message.content));
                    out.push('\n');
                    if !message.sources.is_empty() {
                        out.push_str("### Sources\n\n");
                        for source in &message.sources {
                            out.push_str(&format!(
                                "{}. [{}]({})\n",
                                source.index, source.title, source.url
                            ));
                        }
                        out.push('\n');
                    }
                }
            }
        }
        out
    }

    /// Sum usage across the chat.
    pub fn total_usage(&self) -> TokenUsage {
        let mut total = TokenUsage::default();
        for message in &self.messages {
            if let Some(usage) = message.usage {
                total.prompt_tokens += usage.prompt_tokens;
                total.completion_tokens += usage.completion_tokens;
            }
        }
        total
    }

    /// Context/token/cost meter for the chat.
    pub fn context_meter(&self, config: &AiConfig, extra_context_tokens: u64) -> ContextMeter {
        let usage = self.total_usage();
        let estimated = estimate_tokens(&self.to_plain_text()) + extra_context_tokens;
        let (context_window, cost_usd) = match self
            .model
            .as_ref()
            .and_then(|reference| config.resolve_model(reference))
        {
            Some((_, model)) => {
                let cost = (usage.prompt_tokens as f64 / 1_000_000.0)
                    * model.input_cost_per_million
                    + (usage.completion_tokens as f64 / 1_000_000.0)
                        * model.output_cost_per_million;
                (model.context_window, cost)
            }
            None => (0, 0.0),
        };
        let used_tokens = usage.total().max(estimated);
        let fraction = if context_window > 0 {
            (used_tokens as f32 / context_window as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        ContextMeter {
            used_tokens,
            context_window,
            fraction,
            cost_usd,
        }
    }
}

/// Context/token/cost display values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextMeter {
    pub used_tokens: u64,
    pub context_window: u32,
    pub fraction: f32,
    pub cost_usd: f64,
}

impl ContextMeter {
    pub fn label(&self) -> String {
        if self.context_window > 0 {
            format!(
                "{} / {} tokens · ${:.4}",
                self.used_tokens, self.context_window, self.cost_usd
            )
        } else {
            format!("{} tokens · ${:.4}", self.used_tokens, self.cost_usd)
        }
    }
}

/// Rough token estimate for local metering.
pub fn estimate_tokens(text: &str) -> u64 {
    ((text.chars().count() as u64) / 4)
        .max(1)
        .min(u64::from(u32::MAX))
}

/// Derive a short chat title from a prompt.
pub fn title_from_prompt(prompt: &str) -> String {
    let line = prompt
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("New chat")
        .trim();
    let mut title: String = line.chars().take(60).collect();
    if line.chars().count() > 60 {
        title.push('…');
    }
    title
}

/// Retention filtering: pinned chats are always kept.
pub fn apply_retention(chats: Vec<Chat>, retention: RetentionPreset, now_ms: u64) -> Vec<Chat> {
    let Some(window) = retention.window_ms() else {
        return chats;
    };
    chats
        .into_iter()
        .filter(|chat| chat.pinned || now_ms.saturating_sub(chat.updated_at) <= window)
        .collect()
}

/// True when the chat is expired by the retention preset (pinned never expire).
pub fn is_expired(chat: &Chat, retention: RetentionPreset, now_ms: u64) -> bool {
    !chat.pinned
        && retention
            .window_ms()
            .is_some_and(|window| now_ms.saturating_sub(chat.updated_at) > window)
}

/// Day bucket heading used by the history sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatDayGroup {
    pub label: String,
    pub chats: Vec<Chat>,
}

/// Group chats by local calendar day, pinned chats first, newest first.
pub fn group_by_day(chats: &[Chat], now_ms: u64) -> Vec<ChatDayGroup> {
    let today = civil_day(now_ms);
    let mut pinned: Vec<Chat> = chats.iter().filter(|chat| chat.pinned).cloned().collect();
    pinned.sort_by_key(|chat| std::cmp::Reverse(chat.updated_at));
    let mut rest: Vec<&Chat> = chats.iter().filter(|chat| !chat.pinned).collect();
    rest.sort_by_key(|chat| std::cmp::Reverse(chat.updated_at));
    let mut groups: Vec<ChatDayGroup> = Vec::new();
    if !pinned.is_empty() {
        groups.push(ChatDayGroup {
            label: "Pinned".to_owned(),
            chats: pinned,
        });
    }
    for chat in rest {
        let day = civil_day(chat.updated_at);
        let label = day_label(day, today);
        match groups.last_mut() {
            Some(group) if group.label == label && group.label != "Pinned" => {
                group.chats.push(chat.clone());
            }
            _ => groups.push(ChatDayGroup {
                label,
                chats: vec![chat.clone()],
            }),
        }
    }
    groups
}

const DAY_MS: u64 = 86_400_000;

fn civil_day(ms: u64) -> (i64, u32, u32) {
    let days = (ms / DAY_MS) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

fn weekday(day: (i64, u32, u32)) -> &'static str {
    let days = days_from_civil(day);
    // 1970-01-01 was a Thursday.
    let index = (days + 4).rem_euclid(7);
    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][index as usize]
}

fn days_from_civil((year, month, day): (i64, u32, u32)) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn day_label(day: (i64, u32, u32), today: (i64, u32, u32)) -> String {
    let diff = days_from_civil(today) - days_from_civil(day);
    if diff == 0 {
        "Today".to_owned()
    } else if diff == 1 {
        "Yesterday".to_owned()
    } else if (2..7).contains(&diff) {
        weekday(day).to_owned()
    } else {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let month = MONTHS[(day.1 as usize).saturating_sub(1).min(11)];
        format!("{} {}, {}", month, day.2, day.0)
    }
}

/// Pick the chat to reopen when the AI Chat window opens, honoring the
/// "reopen recent" setting. `last_closed_at` is when the window was closed.
pub fn chat_to_reopen(
    chats: &[Chat],
    reopen: ReopenRecent,
    last_closed_at: Option<u64>,
    now_ms: u64,
) -> Option<&Chat> {
    let window_ms = reopen.window_secs()?.saturating_mul(1000);
    let closed_at = last_closed_at?;
    if now_ms.saturating_sub(closed_at) > window_ms {
        return None;
    }
    chats
        .iter()
        .filter(|chat| !chat.is_empty())
        .max_by_key(|chat| chat.updated_at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ModelConfig, ProviderConfig, ProviderKind};

    fn sample_chat(id: &str, at: u64) -> Chat {
        let mut chat = Chat::new(id, at);
        chat.messages.push(Message::user("u1", "Hello there", at));
        let mut reply = Message::assistant("a1", at + 1);
        reply.content = "**Hi!**".to_owned();
        reply.sources.push(SourceCitation {
            index: 1,
            title: "Example".to_owned(),
            url: "https://example.com".to_owned(),
            snippet: String::new(),
        });
        chat.messages.push(reply);
        chat.refresh_title();
        chat
    }

    #[test]
    fn empty_chats_are_detected() {
        let chat = Chat::new("empty", 0);
        assert!(chat.is_empty());
        let mut chat = Chat::new("blank-assistant", 0);
        chat.messages.push(Message::assistant("a", 0));
        assert!(chat.is_empty());
        let chat = sample_chat("ok", 0);
        assert!(!chat.is_empty());
        assert_eq!(chat.title, "Hello there");
    }

    #[test]
    fn rename_and_pin() {
        let mut chat = sample_chat("c", 0);
        assert!(!chat.rename("  "));
        assert!(chat.rename("  Renamed  "));
        assert_eq!(chat.title, "Renamed");
        assert!(chat.toggle_pin());
        assert!(chat.pinned);
        assert!(!chat.toggle_pin());
    }

    #[test]
    fn markdown_export_contains_sources_and_title() {
        let chat = sample_chat("c", 0);
        let md = chat.to_markdown();
        assert!(md.starts_with("# Hello there"));
        assert!(md.contains("## You"));
        assert!(md.contains("## Assistant"));
        assert!(md.contains("https://example.com"));
        assert!(md.contains("**Hi!**"));
    }

    #[test]
    fn retention_keeps_pinned_and_recent() {
        let now = 1_000 * DAY_MS;
        let old = sample_chat("old", now - 40 * DAY_MS);
        let mut pinned = sample_chat("pinned", now - 400 * DAY_MS);
        pinned.pinned = true;
        let recent = sample_chat("recent", now - 2 * DAY_MS);
        let kept = apply_retention(
            vec![old.clone(), pinned, recent.clone()],
            RetentionPreset::ThirtyDays,
            now,
        );
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().any(|c| c.id == "pinned"));
        assert!(kept.iter().any(|c| c.id == "recent"));
        assert_eq!(
            apply_retention(vec![old.clone()], RetentionPreset::Forever, now).len(),
            1
        );
        assert!(is_expired(&old, RetentionPreset::ThirtyDays, now));
    }

    #[test]
    fn day_grouping_orders_pinned_then_recent() {
        let now = 20_000 * DAY_MS + 12 * 3_600_000;
        let mut pinned = sample_chat("pin", now - 10 * DAY_MS);
        pinned.pinned = true;
        let today = sample_chat("today", now - 1000);
        let yesterday = sample_chat("yesterday", now - DAY_MS - 1000);
        let groups = group_by_day(&[yesterday, pinned, today], now);
        assert_eq!(groups[0].label, "Pinned");
        assert_eq!(groups[1].label, "Today");
        assert_eq!(groups[2].label, "Yesterday");
    }

    #[test]
    fn reopen_recent_respects_window() {
        let now = 1_000_000;
        let chats = vec![sample_chat("a", now - 1000)];
        assert!(chat_to_reopen(&chats, ReopenRecent::Never, Some(now - 1000), now).is_none());
        assert!(chat_to_reopen(&chats, ReopenRecent::TwoMinutes, None, now).is_none());
        assert!(
            chat_to_reopen(&chats, ReopenRecent::TwoMinutes, Some(now - 121_000), now).is_none()
        );
        let found =
            chat_to_reopen(&chats, ReopenRecent::TwoMinutes, Some(now - 60_000), now).unwrap();
        assert_eq!(found.id, "a");
    }

    #[test]
    fn context_meter_reports_tokens_and_cost() {
        let mut config = AiConfig::default();
        let mut provider = ProviderConfig::preset(ProviderKind::OpenAi);
        provider.enabled = true;
        provider.models = vec![ModelConfig::new("m", 1000, 2.0, 8.0)];
        config.providers = vec![provider];
        let mut chat = sample_chat("c", 0);
        chat.model = Some(ModelRef::new("openai", "m"));
        chat.messages[1].usage = Some(TokenUsage {
            prompt_tokens: 100_000,
            completion_tokens: 50_000,
        });
        let meter = chat.context_meter(&config, 0);
        assert_eq!(meter.used_tokens, 150_000);
        assert_eq!(meter.context_window, 1000);
        assert!((meter.cost_usd - 0.6).abs() < 1e-9);
        assert!(meter.fraction > 0.99);
    }
}
