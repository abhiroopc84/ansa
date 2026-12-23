//! Provider integrations: request builders, SSE streaming and model listing.
//!
//! Supported HTTP families: OpenAI, Anthropic, Gemini, OpenRouter,
//! OpenAI-compatible servers and local Ollama. CLI providers live in `cli.rs`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};
use url::Url;

use crate::attachments::{AttachmentKind, PreparedAttachment, base64_encode};
use crate::chat::{Role, TokenUsage};
use crate::config::{
    AiConfig, HeaderPair, ModelCapabilities, ModelConfig, ProviderConfig, ProviderKind,
    ReasoningEffort,
};
use crate::error::{AiError, AiResult};

/// Maximum bytes read from a non-streaming API response.
pub const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// Maximum length of a single SSE line.
pub const MAX_SSE_LINE_BYTES: usize = 1024 * 1024;

/// One outbound HTTP request.
#[derive(Clone, Debug)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    pub timeout: Duration,
}

/// Complete non-streaming HTTP response.
#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// HTTP transport abstraction (real blocking transport or test double).
pub trait HttpTransport: Send + Sync {
    /// Send a request and read a bounded response body.
    fn send_json(&self, request: &HttpRequest) -> AiResult<HttpResponse>;

    /// Send a request and invoke `on_line` for each response body line until
    /// EOF or until the callback returns `false`.
    fn stream_lines(
        &self,
        request: &HttpRequest,
        on_line: &mut dyn FnMut(&str) -> bool,
    ) -> AiResult<()>;
}

/// Blocking transport backed by `zed_reqwest`.
pub struct ReqwestTransport;

impl HttpTransport for ReqwestTransport {
    fn send_json(&self, request: &HttpRequest) -> AiResult<HttpResponse> {
        let client = zed_reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(request.timeout)
            .user_agent("Ansa/0.1 AI")
            .build()
            .map_err(|error| AiError::Http(error.to_string()))?;
        let method = zed_reqwest::Method::from_bytes(request.method.as_bytes())
            .map_err(|_| AiError::Http("invalid HTTP method".to_owned()))?;
        let mut builder = client.request(method, &request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        if let Some(body) = &request.body {
            builder = builder.body(body.clone());
        }
        let mut response = builder
            .send()
            .map_err(|error| AiError::Http(error.to_string()))?;
        let status = response.status().as_u16();
        let mut body = Vec::new();
        response
            .by_ref()
            .take((MAX_RESPONSE_BYTES + 1) as u64)
            .read_to_end(&mut body)
            .map_err(|error| AiError::Http(error.to_string()))?;
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(AiError::Limit(
                "provider response exceeded size limit".to_owned(),
            ));
        }
        if !(200..300).contains(&status) {
            let text = String::from_utf8_lossy(&body);
            return Err(AiError::Provider(format!(
                "HTTP {status}: {}",
                truncate_error(&text)
            )));
        }
        Ok(HttpResponse {
            status,
            body: String::from_utf8_lossy(&body).into_owned(),
        })
    }

    fn stream_lines(
        &self,
        request: &HttpRequest,
        on_line: &mut dyn FnMut(&str) -> bool,
    ) -> AiResult<()> {
        let client = zed_reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(request.timeout)
            .user_agent("Ansa/0.1 AI")
            .build()
            .map_err(|error| AiError::Http(error.to_string()))?;
        let method = zed_reqwest::Method::from_bytes(request.method.as_bytes())
            .map_err(|_| AiError::Http("invalid HTTP method".to_owned()))?;
        let mut builder = client.request(method, &request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        if let Some(body) = &request.body {
            builder = builder.body(body.clone());
        }
        let response = builder
            .send()
            .map_err(|error| AiError::Http(error.to_string()))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            let mut body = String::new();
            response
                .take(16 * 1024)
                .read_to_string(&mut body)
                .map_err(|error| AiError::Http(error.to_string()))?;
            return Err(AiError::Provider(format!(
                "HTTP {status}: {}",
                truncate_error(&body)
            )));
        }
        let mut reader = BufReader::new(response);
        let mut line = String::new();
        loop {
            line.clear();
            let read = reader
                .read_line(&mut line)
                .map_err(|error| AiError::Http(error.to_string()))?;
            if read == 0 {
                break;
            }
            if line.len() > MAX_SSE_LINE_BYTES {
                return Err(AiError::Limit("SSE line exceeded size limit".to_owned()));
            }
            if !on_line(line.trim_end_matches(['\r', '\n'])) {
                break;
            }
        }
        Ok(())
    }
}

fn truncate_error(text: &str) -> String {
    let trimmed = text.trim();
    let mut out: String = trimmed.chars().take(500).collect();
    if trimmed.chars().count() > 500 {
        out.push('…');
    }
    out
}

/// Remove any occurrence of a secret from an error message.
pub fn redact_secret(text: &str, secret: Option<&str>) -> String {
    match secret.filter(|secret| !secret.is_empty()) {
        Some(secret) => text.replace(secret, "[redacted]"),
        None => text.to_owned(),
    }
}

/// One tool call requested by a model or echoed back in history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// Tool schema offered to the model.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// Role in a provider request (includes tool results).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestRole {
    User,
    Assistant,
    Tool,
}

/// One message sent to a provider.
#[derive(Clone, Debug, PartialEq)]
pub struct ProviderMessage {
    pub role: RequestRole,
    pub text: String,
    pub attachments: Vec<PreparedAttachment>,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_calls: Vec<ToolCall>,
}

impl ProviderMessage {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: RequestRole::User,
            text: text.into(),
            attachments: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: Vec::new(),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: RequestRole::Assistant,
            text: text.into(),
            attachments: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: Vec::new(),
        }
    }

    pub fn tool_result(
        call_id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            role: RequestRole::Tool,
            text: content.into(),
            attachments: Vec::new(),
            tool_call_id: Some(call_id.into()),
            tool_name: Some(name.into()),
            tool_calls: Vec::new(),
        }
    }
}

/// A complete chat request.
#[derive(Clone, Debug)]
pub struct ProviderRequest {
    pub system: Option<String>,
    pub messages: Vec<ProviderMessage>,
    pub max_tokens: u32,
    pub reasoning: ReasoningEffort,
    pub tools: Vec<ToolSpec>,
}

impl ProviderRequest {
    pub fn new(messages: Vec<ProviderMessage>) -> Self {
        Self {
            system: None,
            messages,
            max_tokens: 4096,
            reasoning: ReasoningEffort::Auto,
            tools: Vec::new(),
        }
    }
}

/// Incremental stream event.
#[derive(Clone, Debug, PartialEq)]
pub enum StreamEvent {
    TextDelta(String),
    ReasoningDelta(String),
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments_delta: String,
    },
    Usage(TokenUsage),
    Done,
}

/// Final result of a streamed completion.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompletionResult {
    pub content: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: TokenUsage,
    pub finish_reason: Option<String>,
}

/// Price a completion using the model table.
pub fn estimate_cost(model: &ModelConfig, usage: TokenUsage) -> f64 {
    (usage.prompt_tokens as f64 / 1_000_000.0) * model.input_cost_per_million
        + (usage.completion_tokens as f64 / 1_000_000.0) * model.output_cost_per_million
}

fn api_key(provider: &ProviderConfig, key: Option<&str>) -> AiResult<Option<String>> {
    match key {
        Some(key) if !key.trim().is_empty() => Ok(Some(key.to_owned())),
        _ => {
            if provider.is_loopback() {
                Ok(None)
            } else {
                Err(AiError::InvalidConfig(format!(
                    "provider {:?} has no API key configured",
                    provider.id
                )))
            }
        }
    }
}

fn base_url(provider: &ProviderConfig) -> AiResult<String> {
    crate::config::normalize_base_url(&provider.base_url)
}

fn base_headers(provider: &ProviderConfig, key: Option<&str>) -> Vec<(String, String)> {
    let mut headers = vec![
        ("content-type".to_owned(), "application/json".to_owned()),
        ("accept".to_owned(), "text/event-stream".to_owned()),
    ];
    if let Some(key) = key {
        match provider.kind {
            ProviderKind::Anthropic => {
                headers.push(("x-api-key".to_owned(), key.to_owned()));
                headers.push(("anthropic-version".to_owned(), "2023-06-01".to_owned()));
            }
            ProviderKind::Gemini => {
                headers.push(("x-goog-api-key".to_owned(), key.to_owned()));
            }
            _ => {
                headers.push(("authorization".to_owned(), format!("Bearer {key}")));
            }
        }
    }
    if provider.kind == ProviderKind::OpenRouter {
        headers.push(("x-title".to_owned(), "ansa".to_owned()));
    }
    for HeaderPair { name, value } in &provider.extra_headers {
        headers.push((name.trim().to_owned(), value.clone()));
    }
    headers
}

/// Build the streaming request for one provider.
pub fn build_stream_request(
    provider: &ProviderConfig,
    key: Option<&str>,
    model: &ModelConfig,
    request: &ProviderRequest,
) -> AiResult<HttpRequest> {
    match provider.kind {
        ProviderKind::OpenAi
        | ProviderKind::OpenRouter
        | ProviderKind::OpenAiCompatible
        | ProviderKind::Ollama => build_openai_request(provider, key, model, request),
        ProviderKind::Anthropic => build_anthropic_request(provider, key, model, request),
        ProviderKind::Gemini => build_gemini_request(provider, key, model, request),
        ProviderKind::Cli => Err(AiError::Unsupported(
            "CLI providers are invoked through cli::invoke_cli".to_owned(),
        )),
    }
}

fn build_openai_request(
    provider: &ProviderConfig,
    key: Option<&str>,
    model: &ModelConfig,
    request: &ProviderRequest,
) -> AiResult<HttpRequest> {
    let key = api_key(provider, key)?;
    let base = base_url(provider)?;
    let mut messages = Vec::new();
    if let Some(system) = request
        .system
        .as_ref()
        .filter(|text| !text.trim().is_empty())
    {
        messages.push(json!({"role": "system", "content": system}));
    }
    for message in &request.messages {
        match message.role {
            RequestRole::User => {
                let images: Vec<&PreparedAttachment> = message
                    .attachments
                    .iter()
                    .filter(|attachment| attachment.kind == AttachmentKind::Image)
                    .collect();
                if images.is_empty() {
                    messages.push(json!({"role": "user", "content": message.text}));
                } else {
                    let mut parts = vec![json!({"type": "text", "text": message.text})];
                    for image in images {
                        let data = base64_encode(&image.bytes);
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": {"url": format!("data:{};base64,{}", image.mime, data)}
                        }));
                    }
                    messages.push(json!({"role": "user", "content": parts}));
                }
            }
            RequestRole::Assistant => {
                if message.tool_calls.is_empty() {
                    messages.push(json!({"role": "assistant", "content": message.text}));
                } else {
                    let calls: Vec<Value> = message
                        .tool_calls
                        .iter()
                        .map(|call| {
                            json!({
                                "id": call.id,
                                "type": "function",
                                "function": {"name": call.name, "arguments": call.arguments}
                            })
                        })
                        .collect();
                    messages.push(json!({
                        "role": "assistant",
                        "content": if message.text.is_empty() { Value::Null } else { Value::String(message.text.clone()) },
                        "tool_calls": calls
                    }));
                }
            }
            RequestRole::Tool => {
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": message.tool_call_id.clone().unwrap_or_default(),
                    "content": message.text
                }));
            }
        }
    }
    let mut body = json!({
        "model": model.id,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
        "max_tokens": request.max_tokens,
    });
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters
                    }
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
    }
    let supports_reasoning = !model.reasoning_levels.is_empty()
        || model.id.to_ascii_lowercase().starts_with('o')
        || model.id.to_ascii_lowercase().starts_with("gpt-5");
    if supports_reasoning {
        match request.reasoning {
            ReasoningEffort::Auto | ReasoningEffort::Off => {}
            ReasoningEffort::Low => body["reasoning_effort"] = json!("low"),
            ReasoningEffort::Medium => body["reasoning_effort"] = json!("medium"),
            ReasoningEffort::High => body["reasoning_effort"] = json!("high"),
        }
    }
    Ok(HttpRequest {
        method: "POST".to_owned(),
        url: format!("{base}/chat/completions"),
        headers: base_headers(provider, key.as_deref()),
        body: Some(body.to_string()),
        timeout: Duration::from_secs(600),
    })
}

fn build_anthropic_request(
    provider: &ProviderConfig,
    key: Option<&str>,
    model: &ModelConfig,
    request: &ProviderRequest,
) -> AiResult<HttpRequest> {
    let key = api_key(provider, key)?;
    let base = base_url(provider)?;
    let mut messages: Vec<Value> = Vec::new();
    for message in &request.messages {
        match message.role {
            RequestRole::User => {
                let mut blocks: Vec<Value> = Vec::new();
                if !message.text.is_empty() {
                    blocks.push(json!({"type": "text", "text": message.text}));
                }
                for attachment in &message.attachments {
                    match attachment.kind {
                        AttachmentKind::Image => blocks.push(json!({
                            "type": "image",
                            "source": {"type": "base64", "media_type": attachment.mime, "data": base64_encode(&attachment.bytes)}
                        })),
                        AttachmentKind::Pdf => blocks.push(json!({
                            "type": "document",
                            "source": {"type": "base64", "media_type": "application/pdf", "data": base64_encode(&attachment.bytes)}
                        })),
                        AttachmentKind::Text => {}
                    }
                }
                if blocks.is_empty() {
                    blocks.push(json!({"type": "text", "text": ""}));
                }
                messages.push(json!({"role": "user", "content": blocks}));
            }
            RequestRole::Assistant => {
                let mut blocks: Vec<Value> = Vec::new();
                if !message.text.is_empty() {
                    blocks.push(json!({"type": "text", "text": message.text}));
                }
                for call in &message.tool_calls {
                    let input: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.name,
                        "input": input
                    }));
                }
                if blocks.is_empty() {
                    blocks.push(json!({"type": "text", "text": ""}));
                }
                messages.push(json!({"role": "assistant", "content": blocks}));
            }
            RequestRole::Tool => {
                let result = json!({
                    "type": "tool_result",
                    "tool_use_id": message.tool_call_id.clone().unwrap_or_default(),
                    "content": message.text
                });
                // Tool results are user-role content blocks in the Anthropic API.
                if let Some(last) = messages.last_mut()
                    && last.get("role").and_then(Value::as_str) == Some("user")
                    && let Some(content) = last.get_mut("content").and_then(Value::as_array_mut)
                {
                    content.push(result);
                } else {
                    messages.push(json!({"role": "user", "content": [result]}));
                }
            }
        }
    }
    let mut body = json!({
        "model": model.id,
        "max_tokens": request.max_tokens,
        "stream": true,
        "messages": messages,
    });
    if let Some(system) = request
        .system
        .as_ref()
        .filter(|text| !text.trim().is_empty())
    {
        body["system"] = json!(system);
    }
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.parameters
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
    }
    if !model.reasoning_levels.is_empty() {
        let budget = match request.reasoning {
            ReasoningEffort::Auto | ReasoningEffort::Off => None,
            ReasoningEffort::Low => Some(2048),
            ReasoningEffort::Medium => Some(4096),
            ReasoningEffort::High => Some(8192),
        };
        if let Some(budget) = budget {
            body["max_tokens"] = json!(request.max_tokens.max(budget + 1024));
            body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
        }
    }
    Ok(HttpRequest {
        method: "POST".to_owned(),
        url: format!("{base}/messages"),
        headers: base_headers(provider, key.as_deref()),
        body: Some(body.to_string()),
        timeout: Duration::from_secs(600),
    })
}

fn build_gemini_request(
    provider: &ProviderConfig,
    key: Option<&str>,
    model: &ModelConfig,
    request: &ProviderRequest,
) -> AiResult<HttpRequest> {
    let key = api_key(provider, key)?;
    let base = base_url(provider)?;
    let mut contents: Vec<Value> = Vec::new();
    for message in &request.messages {
        match message.role {
            RequestRole::User => {
                let mut parts: Vec<Value> = Vec::new();
                if !message.text.is_empty() {
                    parts.push(json!({"text": message.text}));
                }
                for attachment in &message.attachments {
                    if matches!(attachment.kind, AttachmentKind::Image | AttachmentKind::Pdf) {
                        parts.push(json!({
                            "inlineData": {
                                "mimeType": attachment.mime,
                                "data": base64_encode(&attachment.bytes)
                            }
                        }));
                    }
                }
                if parts.is_empty() {
                    parts.push(json!({"text": ""}));
                }
                contents.push(json!({"role": "user", "parts": parts}));
            }
            RequestRole::Assistant => {
                let mut parts: Vec<Value> = Vec::new();
                if !message.text.is_empty() {
                    parts.push(json!({"text": message.text}));
                }
                for call in &message.tool_calls {
                    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
                    parts.push(json!({"functionCall": {"name": call.name, "args": args}}));
                }
                if parts.is_empty() {
                    parts.push(json!({"text": ""}));
                }
                contents.push(json!({"role": "model", "parts": parts}));
            }
            RequestRole::Tool => {
                let name = message.tool_name.clone().unwrap_or_default();
                let part = json!({
                    "functionResponse": {
                        "name": name,
                        "response": {"result": message.text}
                    }
                });
                contents.push(json!({"role": "user", "parts": [part]}));
            }
        }
    }
    let mut body = json!({
        "contents": contents,
        "generationConfig": {"maxOutputTokens": request.max_tokens},
    });
    if let Some(system) = request
        .system
        .as_ref()
        .filter(|text| !text.trim().is_empty())
    {
        body["systemInstruction"] = json!({"parts": [{"text": system}]});
    }
    if !request.tools.is_empty() {
        let declarations: Vec<Value> = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.parameters
                })
            })
            .collect();
        body["tools"] = json!([{"functionDeclarations": declarations}]);
    }
    if !model.reasoning_levels.is_empty() {
        let budget = match request.reasoning {
            ReasoningEffort::Auto | ReasoningEffort::Off => None,
            ReasoningEffort::Low => Some(1024),
            ReasoningEffort::Medium => Some(4096),
            ReasoningEffort::High => Some(8192),
        };
        if let Some(budget) = budget {
            body["generationConfig"]["thinkingConfig"] = json!({"thinkingBudget": budget});
        }
    }
    let model_path = model.id.trim_start_matches("models/");
    let encoded_model = url_path_segment(model_path);
    Ok(HttpRequest {
        method: "POST".to_owned(),
        url: format!("{base}/models/{encoded_model}:streamGenerateContent?alt=sse"),
        headers: base_headers(provider, key.as_deref()),
        body: Some(body.to_string()),
        timeout: Duration::from_secs(600),
    })
}

fn url_path_segment(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Extract the SSE data payload from a line.
pub fn sse_payload(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let data = trimmed.strip_prefix("data:")?;
    Some(data.strip_prefix(' ').unwrap_or(data))
}

/// Parse one SSE data payload into stream events for the provider family.
pub fn parse_stream_payload(kind: ProviderKind, payload: &str) -> Vec<StreamEvent> {
    if payload == "[DONE]" {
        return vec![StreamEvent::Done];
    }
    let Ok(value) = serde_json::from_str::<Value>(payload) else {
        return Vec::new();
    };
    if let Some(message) = value
        .get("error")
        .and_then(|error| error.get("message").or(Some(error)))
        .and_then(Value::as_str)
    {
        return vec![StreamEvent::TextDelta(format!(
            "\n[provider error: {message}]\n"
        ))];
    }
    match kind {
        ProviderKind::OpenAi
        | ProviderKind::OpenRouter
        | ProviderKind::OpenAiCompatible
        | ProviderKind::Ollama => parse_openai_chunk(&value),
        ProviderKind::Anthropic => parse_anthropic_chunk(&value),
        ProviderKind::Gemini => parse_gemini_chunk(&value),
        ProviderKind::Cli => Vec::new(),
    }
}

fn parse_openai_chunk(value: &Value) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    if let Some(usage) = value.get("usage").filter(|usage| !usage.is_null()) {
        events.push(StreamEvent::Usage(TokenUsage {
            prompt_tokens: usage
                .get("prompt_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            completion_tokens: usage
                .get("completion_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0),
        }));
    }
    if let Some(choices) = value.get("choices").and_then(Value::as_array) {
        for choice in choices {
            let delta = choice.get("delta").unwrap_or(&Value::Null);
            if let Some(text) = delta.get("content").and_then(Value::as_str)
                && !text.is_empty()
            {
                events.push(StreamEvent::TextDelta(text.to_owned()));
            }
            let reasoning = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .and_then(Value::as_str);
            if let Some(text) = reasoning
                && !text.is_empty()
            {
                events.push(StreamEvent::ReasoningDelta(text.to_owned()));
            }
            if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
                for call in calls {
                    let index = call.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let id = call.get("id").and_then(Value::as_str).map(str::to_owned);
                    let function = call.get("function");
                    let name = function
                        .and_then(|function| function.get("name"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let arguments_delta = function
                        .and_then(|function| function.get("arguments"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    events.push(StreamEvent::ToolCallDelta {
                        index,
                        id,
                        name,
                        arguments_delta,
                    });
                }
            }
            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                let _ = reason;
                events.push(StreamEvent::Done);
            }
        }
    }
    events
}

fn parse_anthropic_chunk(value: &Value) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "message_start" => {
            if let Some(usage) = value.pointer("/message/usage")
                && let Some(input) = usage.get("input_tokens").and_then(Value::as_u64)
            {
                events.push(StreamEvent::Usage(TokenUsage {
                    prompt_tokens: input,
                    completion_tokens: 0,
                }));
            }
        }
        "content_block_start" => {
            let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            if let Some(block) = value.get("content_block")
                && block.get("type").and_then(Value::as_str) == Some("tool_use")
            {
                events.push(StreamEvent::ToolCallDelta {
                    index,
                    id: block.get("id").and_then(Value::as_str).map(str::to_owned),
                    name: block.get("name").and_then(Value::as_str).map(str::to_owned),
                    arguments_delta: String::new(),
                });
            }
        }
        "content_block_delta" => {
            let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            if let Some(delta) = value.get("delta") {
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        if let Some(text) = delta.get("text").and_then(Value::as_str) {
                            events.push(StreamEvent::TextDelta(text.to_owned()));
                        }
                    }
                    Some("thinking_delta") => {
                        if let Some(text) = delta.get("thinking").and_then(Value::as_str) {
                            events.push(StreamEvent::ReasoningDelta(text.to_owned()));
                        }
                    }
                    Some("input_json_delta") => {
                        let partial = delta
                            .get("partial_json")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        events.push(StreamEvent::ToolCallDelta {
                            index,
                            id: None,
                            name: None,
                            arguments_delta: partial,
                        });
                    }
                    _ => {}
                }
            }
        }
        "message_delta" => {
            if let Some(output) = value
                .pointer("/usage/output_tokens")
                .and_then(Value::as_u64)
            {
                events.push(StreamEvent::Usage(TokenUsage {
                    prompt_tokens: 0,
                    completion_tokens: output,
                }));
            }
        }
        "message_stop" => events.push(StreamEvent::Done),
        "error" => {
            if let Some(message) = value.pointer("/error/message").and_then(Value::as_str) {
                events.push(StreamEvent::TextDelta(format!(
                    "\n[provider error: {message}]\n"
                )));
            }
        }
        _ => {}
    }
    events
}

fn parse_gemini_chunk(value: &Value) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    if let Some(usage) = value.get("usageMetadata") {
        let prompt = usage
            .get("promptTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let completion = usage
            .get("candidatesTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if prompt > 0 || completion > 0 {
            events.push(StreamEvent::Usage(TokenUsage {
                prompt_tokens: prompt,
                completion_tokens: completion,
            }));
        }
    }
    if let Some(candidates) = value.get("candidates").and_then(Value::as_array) {
        for candidate in candidates {
            if let Some(parts) = candidate
                .pointer("/content/parts")
                .and_then(Value::as_array)
            {
                for (index, part) in parts.iter().enumerate() {
                    if let Some(call) = part.get("functionCall") {
                        events.push(StreamEvent::ToolCallDelta {
                            index,
                            id: Some(format!("gemini-call-{index}")),
                            name: call.get("name").and_then(Value::as_str).map(str::to_owned),
                            arguments_delta: call
                                .get("args")
                                .map(Value::to_string)
                                .unwrap_or_else(|| "{}".to_owned()),
                        });
                        continue;
                    }
                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                        if part.get("thought").and_then(Value::as_bool) == Some(true) {
                            events.push(StreamEvent::ReasoningDelta(text.to_owned()));
                        } else {
                            events.push(StreamEvent::TextDelta(text.to_owned()));
                        }
                    }
                }
            }
            if candidate
                .get("finishReason")
                .and_then(Value::as_str)
                .is_some()
            {
                events.push(StreamEvent::Done);
            }
        }
    }
    events
}

/// Stream a completion from an HTTP provider, invoking `on_event` for every
/// delta. Returning `false` from `on_event` stops reading and returns
/// `AiError::Cancelled`.
pub fn stream_completion(
    transport: &dyn HttpTransport,
    provider: &ProviderConfig,
    key: Option<&str>,
    model: &ModelConfig,
    request: &ProviderRequest,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
) -> AiResult<CompletionResult> {
    let http = build_stream_request(provider, key, model, request)?;
    let kind = provider.kind;
    let mut result = CompletionResult::default();
    let mut calls: BTreeMap<usize, ToolCall> = BTreeMap::new();
    let mut cancelled = false;
    let mut stream_error: Option<String> = None;
    let outcome = transport.stream_lines(&http, &mut |line| {
        let Some(payload) = sse_payload(line) else {
            return true;
        };
        let events = parse_stream_payload(kind, payload);
        for event in events {
            match &event {
                StreamEvent::TextDelta(text) => result.content.push_str(text),
                StreamEvent::ReasoningDelta(text) => result.reasoning.push_str(text),
                StreamEvent::Usage(usage) => {
                    if usage.prompt_tokens > 0 {
                        result.usage.prompt_tokens = usage.prompt_tokens;
                    }
                    if usage.completion_tokens > 0 {
                        result.usage.completion_tokens = usage.completion_tokens;
                    }
                }
                StreamEvent::ToolCallDelta {
                    index,
                    id,
                    name,
                    arguments_delta,
                } => {
                    let entry = calls.entry(*index).or_insert_with(|| ToolCall {
                        id: format!("call-{index}"),
                        name: String::new(),
                        arguments: String::new(),
                    });
                    if let Some(id) = id
                        && !id.is_empty()
                    {
                        entry.id = id.clone();
                    }
                    if let Some(name) = name
                        && !name.is_empty()
                    {
                        entry.name = name.clone();
                    }
                    entry.arguments.push_str(arguments_delta);
                }
                StreamEvent::Done => {}
            }
            if !on_event(event) {
                cancelled = true;
                return false;
            }
        }
        true
    });
    if let Err(error) = outcome {
        let message = redact_secret(&error.to_string(), key);
        return Err(AiError::Provider(message));
    }
    if cancelled {
        return Err(AiError::Cancelled);
    }
    if let Some(error) = stream_error.take() {
        return Err(AiError::Provider(error));
    }
    result.tool_calls = calls
        .into_values()
        .filter(|call| !call.name.is_empty())
        .collect();
    Ok(result)
}

/// Build a non-streaming model-listing request.
pub fn build_list_models_request(
    provider: &ProviderConfig,
    key: Option<&str>,
) -> AiResult<HttpRequest> {
    let key = if provider.is_loopback() {
        key.map(str::to_owned)
    } else {
        Some(
            key.filter(|key| !key.trim().is_empty())
                .ok_or_else(|| {
                    AiError::InvalidConfig(format!(
                        "provider {:?} has no API key configured",
                        provider.id
                    ))
                })?
                .to_owned(),
        )
    };
    let base = base_url(provider)?;
    let (url, headers) = match provider.kind {
        ProviderKind::Gemini => (
            format!("{base}/models"),
            vec![
                ("x-goog-api-key".to_owned(), key.clone().unwrap_or_default()),
                ("accept".to_owned(), "application/json".to_owned()),
            ],
        ),
        ProviderKind::Anthropic => (
            format!("{base}/models?limit=100"),
            vec![
                ("x-api-key".to_owned(), key.clone().unwrap_or_default()),
                ("anthropic-version".to_owned(), "2023-06-01".to_owned()),
                ("accept".to_owned(), "application/json".to_owned()),
            ],
        ),
        ProviderKind::Cli => {
            return Err(AiError::Unsupported(
                "CLI providers do not list models over HTTP".to_owned(),
            ));
        }
        _ => {
            let mut headers = vec![("accept".to_owned(), "application/json".to_owned())];
            if let Some(key) = &key {
                headers.push(("authorization".to_owned(), format!("Bearer {key}")));
            }
            if provider.kind == ProviderKind::OpenRouter {
                headers.push(("x-title".to_owned(), "ansa".to_owned()));
            }
            (format!("{base}/models"), headers)
        }
    };
    let mut headers = headers;
    for HeaderPair { name, value } in &provider.extra_headers {
        headers.push((name.trim().to_owned(), value.clone()));
    }
    Ok(HttpRequest {
        method: "GET".to_owned(),
        url,
        headers,
        body: None,
        timeout: Duration::from_secs(30),
    })
}

/// Parse a model list response into model ids (bounded).
pub fn parse_model_list(kind: ProviderKind, body: &str) -> AiResult<Vec<String>> {
    let value: Value = serde_json::from_str(body)
        .map_err(|error| AiError::Provider(format!("invalid model list: {error}")))?;
    let mut ids = Vec::new();
    match kind {
        ProviderKind::Gemini => {
            if let Some(models) = value.get("models").and_then(Value::as_array) {
                for model in models {
                    if let Some(name) = model.get("name").and_then(Value::as_str) {
                        ids.push(name.trim_start_matches("models/").to_owned());
                    }
                }
            }
        }
        _ => {
            if let Some(data) = value.get("data").and_then(Value::as_array) {
                for model in data {
                    if let Some(id) = model.get("id").and_then(Value::as_str) {
                        ids.push(id.to_owned());
                    }
                }
            } else if let Some(models) = value.get("models").and_then(Value::as_array) {
                for model in models {
                    if let Some(name) = model.get("name").and_then(Value::as_str) {
                        ids.push(name.trim_start_matches("models/").to_owned());
                    }
                }
            }
        }
    }
    ids.retain(|id| !id.is_empty() && id.len() <= 200 && !id.chars().any(char::is_control));
    ids.sort();
    ids.dedup();
    ids.truncate(500);
    Ok(ids)
}

/// List models offered by a provider with the stored key.
pub fn list_models(
    transport: &dyn HttpTransport,
    provider: &ProviderConfig,
    key: Option<&str>,
) -> AiResult<Vec<String>> {
    let request = build_list_models_request(provider, key)?;
    let response = transport.send_json(&request)?;
    parse_model_list(provider.kind, &response.body)
}

/// Convenience: resolve provider/model/key from config and stream.
pub fn stream_from_config(
    transport: &dyn HttpTransport,
    store: &crate::store::AiStore,
    config: &AiConfig,
    model_ref: &crate::config::ModelRef,
    request: &ProviderRequest,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
) -> AiResult<(CompletionResult, ModelCapabilities)> {
    if !config.enabled {
        return Err(AiError::Disabled);
    }
    let (provider, model) = config
        .resolve_model(model_ref)
        .ok_or_else(|| AiError::NotFound("configured model not found".to_owned()))?;
    if !provider.enabled || !model.enabled {
        return Err(AiError::InvalidConfig(
            "provider or model is disabled".to_owned(),
        ));
    }
    let key = if provider.kind == ProviderKind::Cli {
        None
    } else {
        store.provider_key(provider)?
    };
    let result = stream_completion(
        transport,
        provider,
        key.as_deref(),
        model,
        request,
        on_event,
    )?;
    Ok((result, provider.capabilities_for(model)))
}

/// Convert chat history to provider messages (images/text injection are
/// handled by the caller via attachments).
pub fn history_messages(history: &[crate::chat::Message]) -> Vec<ProviderMessage> {
    history
        .iter()
        .map(|message| match message.role {
            Role::User => ProviderMessage::user(message.content.clone()),
            Role::Assistant => ProviderMessage::assistant(message.content.clone()),
        })
        .collect()
}

/// Validate that a URL is safe for provider requests (re-export for tests).
pub fn validate_endpoint(url: &str) -> AiResult<Url> {
    let normalized = crate::config::normalize_base_url(url)?;
    Url::parse(&normalized).map_err(|_| AiError::InvalidConfig("invalid URL".to_owned()))
}

/// Base64 helper re-exported for provider adapters in other modules.
pub fn encode_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ModelConfig, ProviderConfig, ProviderKind, ReasoningLevel};
    use std::sync::Mutex;

    struct FakeTransport {
        status: u16,
        body: String,
        lines: Vec<String>,
        requests: Mutex<Vec<HttpRequest>>,
        error: bool,
    }

    impl FakeTransport {
        fn stream(lines: &[&str]) -> Self {
            Self {
                status: 200,
                body: String::new(),
                lines: lines.iter().map(|line| (*line).to_owned()).collect(),
                requests: Mutex::new(Vec::new()),
                error: false,
            }
        }

        fn json(body: &str) -> Self {
            Self {
                status: 200,
                body: body.to_owned(),
                lines: Vec::new(),
                requests: Mutex::new(Vec::new()),
                error: false,
            }
        }
    }

    impl HttpTransport for FakeTransport {
        fn send_json(&self, request: &HttpRequest) -> AiResult<HttpResponse> {
            self.requests.lock().unwrap().push(request.clone());
            if self.error {
                return Err(AiError::Http("boom".to_owned()));
            }
            Ok(HttpResponse {
                status: self.status,
                body: self.body.clone(),
            })
        }

        fn stream_lines(
            &self,
            request: &HttpRequest,
            on_line: &mut dyn FnMut(&str) -> bool,
        ) -> AiResult<()> {
            self.requests.lock().unwrap().push(request.clone());
            for line in &self.lines {
                if !on_line(line) {
                    break;
                }
            }
            Ok(())
        }
    }

    fn openai_provider() -> ProviderConfig {
        let mut provider = ProviderConfig::preset(ProviderKind::OpenAi);
        provider.enabled = true;
        provider
    }

    fn model(id: &str) -> ModelConfig {
        ModelConfig::new(id, 128_000, 1.0, 2.0)
    }

    #[test]
    fn openai_request_has_expected_shape_and_no_key_leak() {
        let provider = openai_provider();
        let request = ProviderRequest {
            system: Some("Be brief".to_owned()),
            messages: vec![ProviderMessage::user("Hello")],
            max_tokens: 100,
            reasoning: ReasoningEffort::Auto,
            tools: vec![],
        };
        let http = build_stream_request(&provider, Some("sk-secret"), &model("gpt-4.1"), &request)
            .unwrap();
        assert_eq!(http.url, "https://api.openai.com/v1/chat/completions");
        assert!(
            http.headers
                .iter()
                .any(|(name, value)| name == "authorization" && value == "Bearer sk-secret")
        );
        let body: Value = serde_json::from_str(http.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["model"], "gpt-4.1");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["role"], "user");
        // Switching to Anthropic never sends the OpenAI key.
        let mut anthropic = ProviderConfig::preset(ProviderKind::Anthropic);
        anthropic.enabled = true;
        let http = build_stream_request(
            &anthropic,
            Some("ak"),
            &model("claude-sonnet-4-5"),
            &request,
        )
        .unwrap();
        assert!(
            http.headers
                .iter()
                .any(|(name, value)| name == "x-api-key" && value == "ak")
        );
        assert!(!http.headers.iter().any(|(name, _)| name == "authorization"));
        assert_eq!(http.url, "https://api.anthropic.com/v1/messages");
    }

    #[test]
    fn anthropic_content_blocks_for_images_and_tools() {
        let mut provider = ProviderConfig::preset(ProviderKind::Anthropic);
        provider.enabled = true;
        let mut user = ProviderMessage::user("Describe");
        user.attachments.push(PreparedAttachment {
            id: "a".to_owned(),
            name: "x.png".to_owned(),
            mime: "image/png".to_owned(),
            kind: AttachmentKind::Image,
            bytes: vec![1, 2, 3],
            text: None,
            width: Some(1),
            height: Some(1),
            resized: false,
        });
        let mut assistant = ProviderMessage::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "toolu_1".to_owned(),
            name: "server__tool".to_owned(),
            arguments: "{\"q\":\"x\"}".to_owned(),
        });
        let request = ProviderRequest {
            system: None,
            messages: vec![
                user,
                assistant,
                ProviderMessage::tool_result("toolu_1", "server__tool", "result"),
            ],
            max_tokens: 256,
            reasoning: ReasoningEffort::Off,
            tools: vec![ToolSpec {
                name: "server__tool".to_owned(),
                description: "d".to_owned(),
                parameters: json!({"type": "object"}),
            }],
        };
        let http =
            build_stream_request(&provider, Some("k"), &model("claude-sonnet-4-5"), &request)
                .unwrap();
        let body: Value = serde_json::from_str(http.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["messages"][0]["content"][1]["type"], "image");
        assert_eq!(body["messages"][1]["content"][0]["type"], "tool_use");
        assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn gemini_request_uses_header_key_and_inline_data() {
        let mut provider = ProviderConfig::preset(ProviderKind::Gemini);
        provider.enabled = true;
        let mut user = ProviderMessage::user("hi");
        user.attachments.push(PreparedAttachment {
            id: "a".to_owned(),
            name: "doc.pdf".to_owned(),
            mime: "application/pdf".to_owned(),
            kind: AttachmentKind::Pdf,
            bytes: vec![9, 8],
            text: None,
            width: None,
            height: None,
            resized: false,
        });
        let request = ProviderRequest::new(vec![user]);
        let http = build_stream_request(
            &provider,
            Some("gem-key"),
            &model("gemini-2.5-pro"),
            &request,
        )
        .unwrap();
        assert!(http.url.starts_with("https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-pro:streamGenerateContent?alt=sse"));
        assert!(!http.url.contains("gem-key"));
        assert!(
            http.headers
                .iter()
                .any(|(name, value)| name == "x-goog-api-key" && value == "gem-key")
        );
        let body: Value = serde_json::from_str(http.body.as_deref().unwrap()).unwrap();
        assert_eq!(
            body["contents"][0]["parts"][1]["inlineData"]["mimeType"],
            "application/pdf"
        );
    }

    #[test]
    fn openai_stream_parses_text_reasoning_tools_and_usage() {
        let provider = openai_provider();
        let transport = FakeTransport::stream(&[
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think\"}}]}",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}",
            "data: {\"choices\":[{\"delta\":{\"content\":\" world\",\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"srv__tool\",\"arguments\":\"{\\\"a\\\":\"}}]}}]}",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"1}\"}}]}}]}",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}",
            "data: [DONE]",
        ]);
        let request = ProviderRequest::new(vec![ProviderMessage::user("hi")]);
        let mut deltas = Vec::new();
        let result = stream_completion(
            &transport,
            &provider,
            Some("k"),
            &model("gpt-4.1"),
            &request,
            &mut |event| {
                if let StreamEvent::TextDelta(text) = event {
                    deltas.push(text);
                }
                true
            },
        )
        .unwrap();
        assert_eq!(result.content, "Hello world");
        assert_eq!(result.reasoning, "think");
        assert_eq!(
            result.usage,
            TokenUsage {
                prompt_tokens: 10,
                completion_tokens: 5
            }
        );
        assert_eq!(result.tool_calls.len(), 1);
        assert_eq!(result.tool_calls[0].id, "call_1");
        assert_eq!(result.tool_calls[0].name, "srv__tool");
        assert_eq!(result.tool_calls[0].arguments, "{\"a\":1}");
        assert_eq!(deltas, vec!["Hello", " world"]);
    }

    #[test]
    fn anthropic_stream_parses_thinking_and_tool_use() {
        let mut provider = ProviderConfig::preset(ProviderKind::Anthropic);
        provider.enabled = true;
        let transport = FakeTransport::stream(&[
            "event: message_start",
            "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":12}}}",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"hmm\"}}",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}",
            "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"srv__t\"}}",
            "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"x\\\":1}\"}}",
            "data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":7}}",
            "data: {\"type\":\"message_stop\"}",
        ]);
        let request = ProviderRequest::new(vec![ProviderMessage::user("hi")]);
        let result = stream_completion(
            &transport,
            &provider,
            Some("k"),
            &model("claude-sonnet-4-5"),
            &request,
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(result.content, "Hi");
        assert_eq!(result.reasoning, "hmm");
        assert_eq!(
            result.usage,
            TokenUsage {
                prompt_tokens: 12,
                completion_tokens: 7
            }
        );
        assert_eq!(result.tool_calls[0].id, "toolu_1");
        assert_eq!(result.tool_calls[0].arguments, "{\"x\":1}");
    }

    #[test]
    fn gemini_stream_parses_text_and_usage() {
        let mut provider = ProviderConfig::preset(ProviderKind::Gemini);
        provider.enabled = true;
        let transport = FakeTransport::stream(&[
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"A\"},{\"text\":\"thinking\",\"thought\":true}]}}]}",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"B\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":3,\"candidatesTokenCount\":4}}",
        ]);
        let request = ProviderRequest::new(vec![ProviderMessage::user("hi")]);
        let result = stream_completion(
            &transport,
            &provider,
            Some("k"),
            &model("gemini-2.5-flash"),
            &request,
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(result.content, "AB");
        assert_eq!(result.reasoning, "thinking");
        assert_eq!(
            result.usage,
            TokenUsage {
                prompt_tokens: 3,
                completion_tokens: 4
            }
        );
    }

    #[test]
    fn cancellation_stops_stream() {
        let provider = openai_provider();
        let transport = FakeTransport::stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"one\"}}]}",
            "data: {\"choices\":[{\"delta\":{\"content\":\"two\"}}]}",
        ]);
        let request = ProviderRequest::new(vec![ProviderMessage::user("hi")]);
        let mut count = 0;
        let error = stream_completion(
            &transport,
            &provider,
            Some("k"),
            &model("gpt-4.1"),
            &request,
            &mut |_| {
                count += 1;
                count < 1
            },
        )
        .unwrap_err();
        assert!(matches!(error, AiError::Cancelled));
        assert_eq!(count, 1);
    }

    #[test]
    fn model_listing_parses_all_shapes() {
        let openai = FakeTransport::json("{\"data\":[{\"id\":\"gpt-4.1\"},{\"id\":\"o3\"}]}");
        let provider = openai_provider();
        let models = list_models(&openai, &provider, Some("k")).unwrap();
        assert_eq!(models, vec!["gpt-4.1", "o3"]);
        let request = openai.requests.lock().unwrap().pop().unwrap();
        assert_eq!(request.url, "https://api.openai.com/v1/models");
        assert_eq!(
            parse_model_list(
                ProviderKind::Gemini,
                "{\"models\":[{\"name\":\"models/gemini-2.5-pro\"}]}"
            )
            .unwrap(),
            vec!["gemini-2.5-pro"]
        );
        assert_eq!(
            parse_model_list(
                ProviderKind::Anthropic,
                "{\"data\":[{\"id\":\"claude-x\"}]}"
            )
            .unwrap(),
            vec!["claude-x"]
        );
    }

    #[test]
    fn missing_key_is_refused_for_remote_providers() {
        let provider = openai_provider();
        let request = ProviderRequest::new(vec![ProviderMessage::user("hi")]);
        assert!(build_stream_request(&provider, None, &model("gpt-4.1"), &request).is_err());
        let mut local = ProviderConfig::preset(ProviderKind::Ollama);
        local.enabled = true;
        let http = build_stream_request(&local, None, &model("llama3.2"), &request).unwrap();
        assert_eq!(http.url, "http://127.0.0.1:11434/v1/chat/completions");
        assert!(!http.headers.iter().any(|(name, _)| name == "authorization"));
    }

    #[test]
    fn reasoning_effort_is_sent_only_for_reasoning_models() {
        let provider = openai_provider();
        let request = ProviderRequest {
            system: None,
            messages: vec![ProviderMessage::user("hi")],
            max_tokens: 100,
            reasoning: ReasoningEffort::High,
            tools: vec![],
        };
        let plain = model("gpt-4.1");
        let body: Value = serde_json::from_str(
            build_stream_request(&provider, Some("k"), &plain, &request)
                .unwrap()
                .body
                .as_deref()
                .unwrap(),
        )
        .unwrap();
        assert!(body.get("reasoning_effort").is_none());
        let reasoning = ModelConfig::new("o3", 200_000, 1.0, 2.0)
            .with_reasoning(&[ReasoningLevel::Low, ReasoningLevel::High]);
        let body: Value = serde_json::from_str(
            build_stream_request(&provider, Some("k"), &reasoning, &request)
                .unwrap()
                .body
                .as_deref()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(body["reasoning_effort"], "high");
    }

    #[test]
    fn redaction_removes_secret_from_errors() {
        let text = redact_secret("failed with key sk-123 in header", Some("sk-123"));
        assert!(!text.contains("sk-123"));
        assert!(text.contains("[redacted]"));
    }
}
