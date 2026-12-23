//! MCP servers: configuration, JSON-RPC clients (HTTP and stdio), OAuth loopback
//! flow, tool discovery, trust policy and bounded tool execution.
//!
//! Nothing here executes while `AiConfig::mcp_enabled` is false. Tools are only
//! offered to models whose capability table includes tools (API providers and
//! the Codex/Claude CLI adapters).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::chat::{Chat, ToolCallStatus};
use crate::config::{
    AiConfig, McpAuthConfig, McpLimits, McpServerConfig, McpTransport, McpTrust, ModelConfig,
    ProviderConfig,
};
use crate::error::{AiError, AiResult};
use crate::provider::{HttpRequest, HttpTransport};
use crate::store::AiStore;

/// MCP protocol version requested during initialize.
pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
/// Maximum serialized size accepted from one MCP response.
pub const MAX_MCP_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// Maximum tools kept from one server.
pub const MAX_MCP_TOOLS: usize = 256;

/// One tool exposed by an MCP server.
#[derive(Clone, Debug, PartialEq)]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// A tool plus the server that owns it.
#[derive(Clone, Debug, PartialEq)]
pub struct McpToolBinding {
    pub server_id: String,
    pub server_handle: String,
    pub server_name: String,
    pub tool: McpTool,
}

impl McpToolBinding {
    /// Provider-safe fully-qualified tool name.
    pub fn qualified_name(&self) -> String {
        format!(
            "{}__{}",
            sanitize_tool_component(&self.server_handle),
            sanitize_tool_component(&self.tool.name)
        )
    }
}

/// Sanitize a tool/server component to `[A-Za-z0-9_-]`, bounded to 48 chars.
pub fn sanitize_tool_component(value: &str) -> String {
    let mut out: String = value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    if out.is_empty() {
        out.push('_');
    }
    out
}

/// JSON-RPC client abstraction used by sessions (real transport or test double).
pub trait McpClient: Send {
    fn request(&mut self, method: &str, params: Value) -> AiResult<Value>;
    fn notify(&mut self, method: &str, params: Value) -> AiResult<()>;
    fn shutdown(&mut self) -> AiResult<()>;
}

fn rpc_request(id: u64, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

fn rpc_notification(method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "method": method, "params": params}).to_string()
}

fn parse_rpc_body(body: &str, expected_id: Option<u64>) -> AiResult<Value> {
    // Accept plain JSON or an SSE-style `data:` frame.
    let json_text = if body.trim_start().starts_with('{') || body.trim_start().starts_with('[') {
        body.trim()
    } else {
        body.lines()
            .filter_map(|line| line.trim().strip_prefix("data:"))
            .map(str::trim)
            .find(|line| line.starts_with('{'))
            .ok_or_else(|| AiError::Provider("MCP response was not JSON".to_owned()))?
    };
    let value: Value = serde_json::from_str(json_text)
        .map_err(|error| AiError::Provider(format!("invalid MCP JSON-RPC response: {error}")))?;
    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("MCP error");
        return Err(AiError::Provider(format!("MCP error: {message}")));
    }
    if let Some(id) = expected_id
        && let Some(response_id) = value.get("id")
        && response_id.as_u64() != Some(id)
    {
        return Err(AiError::Provider("MCP response id mismatch".to_owned()));
    }
    Ok(value.get("result").cloned().unwrap_or(Value::Null))
}

/// HTTP MCP client posting JSON-RPC to one endpoint.
pub struct HttpMcpClient {
    transport: Arc<dyn HttpTransport>,
    url: String,
    headers: Vec<(String, String)>,
    timeout: Duration,
    next_id: u64,
}

impl HttpMcpClient {
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        url: String,
        headers: Vec<(String, String)>,
        timeout_secs: u32,
    ) -> Self {
        Self {
            transport,
            url,
            headers,
            timeout: Duration::from_secs(timeout_secs.max(1) as u64),
            next_id: 0,
        }
    }
}

impl McpClient for HttpMcpClient {
    fn request(&mut self, method: &str, params: Value) -> AiResult<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let mut headers = self.headers.clone();
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push((
            "accept".to_owned(),
            "application/json, text/event-stream".to_owned(),
        ));
        let request = HttpRequest {
            method: "POST".to_owned(),
            url: self.url.clone(),
            headers,
            body: Some(rpc_request(id, method, params)),
            timeout: self.timeout,
        };
        let response = self.transport.send_json(&request)?;
        if response.body.len() > MAX_MCP_RESPONSE_BYTES {
            return Err(AiError::Limit(
                "MCP response exceeded the size limit".to_owned(),
            ));
        }
        parse_rpc_body(&response.body, Some(id))
    }

    fn notify(&mut self, method: &str, params: Value) -> AiResult<()> {
        let mut headers = self.headers.clone();
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        let request = HttpRequest {
            method: "POST".to_owned(),
            url: self.url.clone(),
            headers,
            body: Some(rpc_notification(method, params)),
            timeout: self.timeout,
        };
        let _ = self.transport.send_json(&request)?;
        Ok(())
    }

    fn shutdown(&mut self) -> AiResult<()> {
        Ok(())
    }
}

/// stdio MCP client for a local command.
pub struct StdioMcpClient {
    child: Child,
    stdin: Option<ChildStdin>,
    receiver: mpsc::Receiver<String>,
    timeout: Duration,
    stop_timeout: Duration,
    next_id: u64,
}

impl StdioMcpClient {
    pub fn spawn(
        command: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
        timeout_secs: u32,
        stop_timeout_secs: u32,
    ) -> AiResult<Self> {
        let mut process = Command::new(command);
        process
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in env {
            process.env(name, value);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            process.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = process.spawn().map_err(|error| {
            AiError::Provider(format!("could not start MCP server {command:?}: {error}"))
        })?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AiError::Provider("MCP server stdout unavailable".to_owned()))?;
        let stderr = child.stderr.take();
        let (sender, receiver) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(line) => {
                        if line.len() > MAX_MCP_RESPONSE_BYTES {
                            break;
                        }
                        if sender.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        if let Some(stderr) = stderr {
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stderr);
                let mut buffer = [0u8; 1024];
                // Drain and discard stderr; never fill the pipe.
                while matches!(reader.read(&mut buffer), Ok(n) if n > 0) {}
            });
        }
        Ok(Self {
            child,
            stdin,
            receiver,
            timeout: Duration::from_secs(timeout_secs.max(1) as u64),
            stop_timeout: Duration::from_secs(stop_timeout_secs.max(1) as u64),
            next_id: 0,
        })
    }

    fn write_line(&mut self, line: &str) -> AiResult<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| AiError::Provider("MCP server stdin is closed".to_owned()))?;
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()?;
        Ok(())
    }

    fn terminate(&mut self) {
        self.stdin.take();
        let deadline = Instant::now() + self.stop_timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(25))
                }
                _ => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl McpClient for StdioMcpClient {
    fn request(&mut self, method: &str, params: Value) -> AiResult<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.write_line(&rpc_request(id, method, params))?;
        let deadline = Instant::now() + self.timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(AiError::Limit(format!("MCP request {method} timed out")));
            }
            match self.receiver.recv_timeout(deadline - now) {
                Ok(line) => {
                    let Ok(value) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    if value.get("id").and_then(Value::as_u64) != Some(id) {
                        continue;
                    }
                    return parse_rpc_body(&line, Some(id));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(AiError::Limit(format!("MCP request {method} timed out")));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.terminate();
                    return Err(AiError::Provider(
                        "MCP server closed its output before responding".to_owned(),
                    ));
                }
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) -> AiResult<()> {
        self.write_line(&rpc_notification(method, params))
    }

    fn shutdown(&mut self) -> AiResult<()> {
        self.terminate();
        Ok(())
    }
}

impl Drop for StdioMcpClient {
    fn drop(&mut self) {
        self.terminate();
    }
}

/// Perform initialize + tools/list on a connected client.
pub fn handshake(client: &mut dyn McpClient) -> AiResult<Vec<McpTool>> {
    let _ = client.request(
        "initialize",
        json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "ansa", "version": env!("CARGO_PKG_VERSION")}
        }),
    )?;
    client.notify("notifications/initialized", json!({}))?;
    let result = client.request("tools/list", json!({}))?;
    let mut tools = Vec::new();
    if let Some(entries) = result.get("tools").and_then(Value::as_array) {
        for entry in entries {
            let Some(name) = entry.get("name").and_then(Value::as_str) else {
                continue;
            };
            if name.trim().is_empty() || name.len() > 128 {
                continue;
            }
            let description = entry
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(500)
                .collect::<String>();
            let input_schema = entry
                .get("inputSchema")
                .cloned()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
            tools.push(McpTool {
                name: name.to_owned(),
                description,
                input_schema,
            });
            if tools.len() >= MAX_MCP_TOOLS {
                break;
            }
        }
    }
    Ok(tools)
}

/// Build auth headers for an HTTP MCP server from the vault.
pub fn auth_headers(server: &McpServerConfig, store: &AiStore) -> AiResult<Vec<(String, String)>> {
    match &server.auth {
        McpAuthConfig::None => Ok(Vec::new()),
        McpAuthConfig::Header { name, .. } => {
            let Some(value) = store.mcp_secret(server)? else {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} needs a credential stored in the vault",
                    server.id
                )));
            };
            Ok(vec![(name.clone(), value)])
        }
        McpAuthConfig::OAuth { .. } => {
            let Some(token) = load_oauth_token(store, server)? else {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} is not signed in; complete OAuth from Settings → AI",
                    server.id
                )));
            };
            if token.expires_at <= now_secs().saturating_add(30) {
                return Err(AiError::InvalidConfig(format!(
                    "MCP server {:?} OAuth token expired; reconnect from Settings → AI",
                    server.id
                )));
            }
            Ok(vec![(
                "authorization".to_owned(),
                format!("Bearer {}", token.access_token),
            )])
        }
    }
}

/// Open a connection for an MCP server and perform the handshake.
pub fn connect_server(
    server: &McpServerConfig,
    store: &AiStore,
    transport: Arc<dyn HttpTransport>,
) -> AiResult<(Box<dyn McpClient>, Vec<McpTool>)> {
    let timeout = server.timeout_secs.min(server.start_timeout_secs).max(1);
    let mut client: Box<dyn McpClient> = match &server.transport {
        McpTransport::Http { url } => {
            let headers = auth_headers(server, store)?;
            Box::new(HttpMcpClient::new(transport, url.clone(), headers, timeout))
        }
        McpTransport::Command { command, args, env } => Box::new(StdioMcpClient::spawn(
            command,
            args,
            env,
            timeout,
            server.start_timeout_secs.max(1),
        )?),
    };
    match handshake(client.as_mut()) {
        Ok(tools) => Ok((client, tools)),
        Err(error) => {
            let _ = client.shutdown();
            Err(error)
        }
    }
}

/// Running MCP session.
pub struct McpSession {
    pub server_id: String,
    pub handle: String,
    pub tools: Vec<McpTool>,
    client: Box<dyn McpClient>,
}

impl McpSession {
    pub fn call_tool(
        &mut self,
        tool: &str,
        arguments: Value,
        max_bytes: usize,
    ) -> AiResult<String> {
        let result = self
            .client
            .request("tools/call", json!({"name": tool, "arguments": arguments}))?;
        let is_error = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut text = String::new();
        if let Some(content) = result.get("content").and_then(Value::as_array) {
            for item in content {
                match item.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(value) = item.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(value);
                        }
                    }
                    Some(other) => {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(&format!("[{other} content omitted]"));
                    }
                    None => {}
                }
            }
        }
        if text.is_empty() && !result.is_null() {
            text = result.to_string();
        }
        if is_error {
            return Err(AiError::Provider(format!(
                "MCP tool {tool} failed: {}",
                summarize_failure(&text)
            )));
        }
        Ok(truncate_bytes(&text, max_bytes))
    }

    pub fn shutdown(&mut self) {
        let _ = self.client.shutdown();
    }
}

fn truncate_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[truncated at {max_bytes} bytes]", &text[..end])
}

/// Short failure summary for inline tool-call rows.
pub fn summarize_failure(message: &str) -> String {
    let line = message.lines().next().unwrap_or("tool call failed").trim();
    let summary: String = line.chars().take(160).collect();
    if summary.is_empty() {
        "tool call failed".to_owned()
    } else {
        summary
    }
}

/// Lifecycle manager for started MCP servers.
#[derive(Default)]
pub struct McpManager {
    sessions: BTreeMap<String, McpSession>,
}

impl McpManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start (or reuse) one enabled server. Refused while MCP is off.
    pub fn start_server(
        &mut self,
        config: &AiConfig,
        store: &AiStore,
        transport: Arc<dyn HttpTransport>,
        server_id: &str,
    ) -> AiResult<usize> {
        ensure_mcp_enabled(config)?;
        let server = config
            .mcp_servers
            .iter()
            .find(|server| server.id == server_id)
            .ok_or_else(|| AiError::NotFound(format!("MCP server {server_id:?}")))?;
        if !server.enabled {
            return Err(AiError::Unsupported(format!(
                "MCP server {server_id:?} is disabled"
            )));
        }
        if let Some(session) = self.sessions.get(server_id) {
            return Ok(session.tools.len());
        }
        let (mut client, tools) = connect_server(server, store, transport)?;
        if self.sessions.len() >= crate::config::MAX_MCP_SERVERS {
            let _ = client.shutdown();
            return Err(AiError::Limit("too many running MCP servers".to_owned()));
        }
        let count = tools.len();
        self.sessions.insert(
            server.id.clone(),
            McpSession {
                server_id: server.id.clone(),
                handle: server.handle.clone(),
                tools,
                client,
            },
        );
        Ok(count)
    }

    /// Start every enabled server, returning per-server results.
    pub fn start_enabled(
        &mut self,
        config: &AiConfig,
        store: &AiStore,
        transport: Arc<dyn HttpTransport>,
    ) -> Vec<(String, AiResult<usize>)> {
        if !config.mcp_enabled {
            return Vec::new();
        }
        config
            .mcp_servers
            .iter()
            .filter(|server| server.enabled)
            .map(|server| {
                (
                    server.id.clone(),
                    self.start_server(config, store, transport.clone(), &server.id),
                )
            })
            .collect()
    }

    /// Stop one server.
    pub fn stop_server(&mut self, server_id: &str) -> bool {
        match self.sessions.remove(server_id) {
            Some(mut session) => {
                session.shutdown();
                true
            }
            None => false,
        }
    }

    /// Stop every server.
    pub fn stop_all(&mut self) {
        for (_, mut session) in std::mem::take(&mut self.sessions) {
            session.shutdown();
        }
    }

    /// Running server ids.
    pub fn running(&self) -> Vec<&str> {
        self.sessions.keys().map(String::as_str).collect()
    }

    /// Tools of a running server.
    pub fn tools(&self, server_id: &str) -> Option<&[McpTool]> {
        self.sessions
            .get(server_id)
            .map(|session| session.tools.as_slice())
    }

    /// Call a tool on a running server, enforcing the byte limit.
    pub fn call_tool(
        &mut self,
        config: &AiConfig,
        server_id: &str,
        tool: &str,
        arguments: Value,
    ) -> AiResult<String> {
        ensure_mcp_enabled(config)?;
        let session = self
            .sessions
            .get_mut(server_id)
            .ok_or_else(|| AiError::NotFound(format!("MCP server {server_id:?} is not running")))?;
        if !session.tools.iter().any(|entry| entry.name == tool) {
            return Err(AiError::NotFound(format!(
                "MCP server {server_id:?} does not expose tool {tool:?}"
            )));
        }
        session.call_tool(tool, arguments, config.mcp_limits.max_tool_result_bytes)
    }

    /// Test a server connection without keeping it running.
    pub fn test_connection(
        config: &AiConfig,
        store: &AiStore,
        transport: Arc<dyn HttpTransport>,
        server: &McpServerConfig,
    ) -> AiResult<Vec<McpTool>> {
        ensure_mcp_enabled(config)?;
        let (mut client, tools) = connect_server(server, store, transport)?;
        let _ = client.shutdown();
        Ok(tools)
    }
}

impl Drop for McpManager {
    fn drop(&mut self) {
        self.stop_all();
    }
}

/// Require the MCP master switch.
pub fn ensure_mcp_enabled(config: &AiConfig) -> AiResult<()> {
    if !config.mcp_enabled {
        return Err(AiError::Unsupported(
            "MCP is off; enable it in Settings → AI → MCP".to_owned(),
        ));
    }
    Ok(())
}

/// Whether MCP tools may be offered to this provider/model pair.
pub fn offers_mcp_tools(provider: &ProviderConfig, model: &ModelConfig) -> bool {
    provider.capabilities_for(model).tools
}

/// Parse `@handle` mentions matching configured server handles.
pub fn parse_mentions(text: &str, servers: &[McpServerConfig]) -> Vec<String> {
    let mut mentioned = Vec::new();
    for token in text.split_whitespace() {
        let trimmed = token.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '@');
        let Some(handle) = trimmed.strip_prefix('@') else {
            continue;
        };
        let handle: String = handle
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .collect();
        if handle.is_empty() {
            continue;
        }
        if let Some(server) = servers
            .iter()
            .find(|server| server.handle.eq_ignore_ascii_case(&handle))
            && !mentioned.contains(&server.id)
        {
            mentioned.push(server.id.clone());
        }
    }
    mentioned
}

/// Trust decision for a chat (per-chat override, else global).
pub fn trust_for(config: &AiConfig, chat: &Chat) -> McpTrust {
    chat.trust_override.unwrap_or(config.mcp_trust)
}

/// Tool approval decision for one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolApproval {
    Ask,
    Allow,
    Deny,
}

/// Compute tool bindings offered for one message.
pub fn selected_bindings(
    config: &AiConfig,
    chat: &Chat,
    tools_by_server: &BTreeMap<String, Vec<McpTool>>,
    provider: &ProviderConfig,
    model: &ModelConfig,
    message: &str,
) -> Vec<McpToolBinding> {
    if !config.mcp_enabled || !offers_mcp_tools(provider, model) {
        return Vec::new();
    }
    let trust = trust_for(config, chat);
    if trust == McpTrust::NeverAllow {
        return Vec::new();
    }
    let mentions = parse_mentions(message, &config.mcp_servers);
    let mut out = Vec::new();
    for server in &config.mcp_servers {
        if !server.enabled {
            continue;
        }
        let Some(tools) = tools_by_server.get(&server.id) else {
            continue;
        };
        let selection = chat.selected_tools.get(&server.id);
        let include_all = match trust {
            McpTrust::AlwaysAllow => selection.is_none(),
            McpTrust::AskEachChat => selection.is_none() && mentions.contains(&server.id),
            McpTrust::NeverAllow => false,
        };
        for tool in tools {
            let allowed = include_all
                || selection.is_some_and(|names| names.iter().any(|name| name == &tool.name));
            if allowed {
                out.push(McpToolBinding {
                    server_id: server.id.clone(),
                    server_handle: server.handle.clone(),
                    server_name: server.name.clone(),
                    tool: tool.clone(),
                });
            }
        }
    }
    out
}

/// Approval needed before executing a specific tool call.
pub fn approval_for(config: &AiConfig, chat: &Chat, server_id: &str, tool: &str) -> ToolApproval {
    match trust_for(config, chat) {
        McpTrust::NeverAllow => ToolApproval::Deny,
        McpTrust::AlwaysAllow => ToolApproval::Allow,
        McpTrust::AskEachChat => {
            if chat
                .selected_tools
                .get(server_id)
                .is_some_and(|names| names.iter().any(|name| name == tool))
            {
                ToolApproval::Allow
            } else {
                ToolApproval::Ask
            }
        }
    }
}

/// Convert an MCP tool binding to a provider tool spec.
pub fn tool_spec(binding: &McpToolBinding) -> crate::provider::ToolSpec {
    crate::provider::ToolSpec {
        name: binding.qualified_name(),
        description: format!(
            "{} — {}",
            binding.server_name,
            if binding.tool.description.is_empty() {
                binding.tool.name.clone()
            } else {
                binding.tool.description.clone()
            }
        )
        .chars()
        .take(1024)
        .collect(),
        parameters: binding.tool.input_schema.clone(),
    }
}

/// Resolve a qualified tool name back to (server id, tool name).
pub fn resolve_tool_name<'a>(
    bindings: &'a [McpToolBinding],
    qualified: &str,
) -> Option<&'a McpToolBinding> {
    bindings
        .iter()
        .find(|binding| binding.qualified_name() == qualified)
}

/// Check the per-message round budget before starting another round.
pub fn check_round_budget(limits: &McpLimits, rounds_used: u32) -> AiResult<()> {
    if rounds_used >= limits.max_tool_rounds {
        return Err(AiError::Limit(format!(
            "tool-call round limit reached ({} rounds)",
            limits.max_tool_rounds
        )));
    }
    Ok(())
}

/// Check how many calls may still run in this round.
pub fn check_round_calls(limits: &McpLimits, calls_so_far: u32) -> AiResult<()> {
    if calls_so_far >= limits.max_tool_calls_per_round {
        return Err(AiError::Limit(format!(
            "tool-call limit per round reached ({})",
            limits.max_tool_calls_per_round
        )));
    }
    Ok(())
}

/// Execute a tool call honoring trust/approval policy and the MCP switch.
pub fn call_tool_checked(
    manager: &mut McpManager,
    config: &AiConfig,
    chat: &Chat,
    server_id: &str,
    tool: &str,
    arguments: Value,
    approval: ToolApproval,
) -> AiResult<String> {
    ensure_mcp_enabled(config)?;
    if approval == ToolApproval::Deny {
        return Err(AiError::Unsupported("tool call denied".to_owned()));
    }
    if approval == ToolApproval::Ask
        || approval_for(config, chat, server_id, tool) == ToolApproval::Ask
    {
        return Err(AiError::Unsupported("tool call needs approval".to_owned()));
    }
    manager.call_tool(config, server_id, tool, arguments)
}

/// Map a tool call result/error into an inline record.
pub fn tool_record(
    id: &str,
    binding: &McpToolBinding,
    arguments: &str,
    result: &AiResult<String>,
    duration_ms: u64,
) -> crate::chat::ToolCallRecord {
    let (status, summary) = match result {
        Ok(value) => (ToolCallStatus::Succeeded, Some(truncate_bytes(value, 240))),
        Err(error) => (
            ToolCallStatus::Failed,
            Some(summarize_failure(&error.to_string())),
        ),
    };
    crate::chat::ToolCallRecord {
        id: id.to_owned(),
        server: binding.server_handle.clone(),
        tool: binding.tool.name.clone(),
        arguments: arguments.chars().take(400).collect(),
        status,
        summary,
        duration_ms: Some(duration_ms),
    }
}

// --- OAuth loopback flow -----------------------------------------------------

/// PKCE verifier/challenge pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PkcePair {
    pub verifier: String,
    pub challenge: String,
}

/// Generate a random PKCE S256 pair.
pub fn pkce_pair() -> AiResult<PkcePair> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| AiError::Provider(format!("randomness failed: {error}")))?;
    let verifier = base64_url(&bytes);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = base64_url(&digest);
    Ok(PkcePair {
        verifier,
        challenge,
    })
}

fn base64_url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Random OAuth state parameter.
pub fn random_state() -> AiResult<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| AiError::Provider(format!("randomness failed: {error}")))?;
    Ok(base64_url(&bytes))
}

/// Build the OAuth authorization URL for an MCP server.
pub fn build_authorize_url(
    server: &McpServerConfig,
    state: &str,
    challenge: &str,
) -> AiResult<String> {
    let McpAuthConfig::OAuth {
        auth_url,
        client_id,
        scopes,
        redirect_port,
        ..
    } = &server.auth
    else {
        return Err(AiError::Unsupported(
            "MCP server does not use OAuth".to_owned(),
        ));
    };
    let redirect_uri = format!("http://127.0.0.1:{redirect_port}/callback");
    let mut url = url::Url::parse(auth_url)
        .map_err(|_| AiError::InvalidConfig("invalid OAuth auth URL".to_owned()))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("response_type", "code");
        pairs.append_pair("client_id", client_id);
        pairs.append_pair("redirect_uri", &redirect_uri);
        pairs.append_pair("state", state);
        pairs.append_pair("code_challenge", challenge);
        pairs.append_pair("code_challenge_method", "S256");
        if !scopes.is_empty() {
            pairs.append_pair("scope", &scopes.join(" "));
        }
        pairs.append_pair("resource", &server_http_url(server)?);
    }
    Ok(url.to_string())
}

fn server_http_url(server: &McpServerConfig) -> AiResult<String> {
    match &server.transport {
        McpTransport::Http { url } => Ok(url.clone()),
        _ => Err(AiError::InvalidConfig(
            "OAuth is only available for HTTP MCP servers".to_owned(),
        )),
    }
}

/// Wait for the loopback OAuth callback and return its `code` value.
pub fn wait_for_oauth_callback(
    port: u16,
    expected_state: &str,
    timeout: Duration,
) -> AiResult<String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|error| {
        AiError::Http(format!(
            "could not bind OAuth callback port {port}: {error}"
        ))
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|error| AiError::Http(error.to_string()))?;
    let deadline = Instant::now() + timeout;
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let mut buffer = [0u8; 4096];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let target = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("");
                let response_body = "<html><body><p>ansa: OAuth callback received. You can close this tab.</p></body></html>";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response_body.len(),
                    response_body
                );
                let _ = stream.write_all(response.as_bytes());
                let query = target.split_once('?').map_or("", |(_, query)| query);
                return parse_oauth_callback(query, expected_state);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(AiError::Http("OAuth callback timed out".to_owned()));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(error) => return Err(AiError::Http(error.to_string())),
        }
    }
}

/// Parse an OAuth redirect query string into the authorization code.
pub fn parse_oauth_callback(query: &str, expected_state: &str) -> AiResult<String> {
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "code" => code = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            "error" => error = Some(value.into_owned()),
            _ => {}
        }
    }
    if let Some(error) = error {
        return Err(AiError::Provider(format!("OAuth error: {error}")));
    }
    if state.as_deref() != Some(expected_state) {
        return Err(AiError::Provider("OAuth state mismatch".to_owned()));
    }
    code.filter(|code| !code.is_empty())
        .ok_or_else(|| AiError::Provider("OAuth callback had no code".to_owned()))
}

/// Stored OAuth token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthToken {
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_at: u64,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

/// Exchange an authorization code for a token (PKCE).
pub fn exchange_oauth_code(
    transport: &dyn HttpTransport,
    server: &McpServerConfig,
    code: &str,
    verifier: &str,
) -> AiResult<OAuthToken> {
    let McpAuthConfig::OAuth {
        token_url,
        client_id,
        redirect_port,
        ..
    } = &server.auth
    else {
        return Err(AiError::Unsupported(
            "MCP server does not use OAuth".to_owned(),
        ));
    };
    let redirect_uri = format!("http://127.0.0.1:{redirect_port}/callback");
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", code)
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("code_verifier", verifier)
        .finish();
    let request = HttpRequest {
        method: "POST".to_owned(),
        url: token_url.clone(),
        headers: vec![
            (
                "content-type".to_owned(),
                "application/x-www-form-urlencoded".to_owned(),
            ),
            ("accept".to_owned(), "application/json".to_owned()),
        ],
        body: Some(body),
        timeout: Duration::from_secs(30),
    };
    let response = transport.send_json(&request)?;
    parse_oauth_token(&response.body, now_secs())
}

/// Parse an OAuth token response and compute the absolute expiry time.
pub fn parse_oauth_token(body: &str, now: u64) -> AiResult<OAuthToken> {
    let value: Value = serde_json::from_str(body)
        .map_err(|error| AiError::Provider(format!("invalid OAuth token response: {error}")))?;
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| AiError::Provider("OAuth response had no access_token".to_owned()))?
        .to_owned();
    let expires_in = value
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(3600);
    Ok(OAuthToken {
        access_token,
        token_type: value
            .get("token_type")
            .and_then(Value::as_str)
            .unwrap_or("Bearer")
            .to_owned(),
        expires_at: now.saturating_add(expires_in),
        refresh_token: value
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// Store an OAuth token in the vault for an MCP server.
pub fn store_oauth_token(
    store: &AiStore,
    server: &McpServerConfig,
    token: &OAuthToken,
) -> AiResult<()> {
    store.set_mcp_secret(server, &serde_json::to_string(token)?)
}

/// Load an OAuth token from the vault.
pub fn load_oauth_token(store: &AiStore, server: &McpServerConfig) -> AiResult<Option<OAuthToken>> {
    let Some(raw) = store.mcp_secret(server)? else {
        return Ok(None);
    };
    let token: OAuthToken = serde_json::from_str(&raw).map_err(|_| {
        AiError::InvalidConfig(format!("stored OAuth token for {:?} is invalid", server.id))
    })?;
    Ok(Some(token))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::config::{ModelConfig, ProviderConfig, ProviderKind};
    use crate::provider::HttpResponse;
    use std::sync::Mutex;

    struct ScriptedClient {
        calls: Vec<String>,
        tools: Vec<McpTool>,
        shutdown: bool,
    }

    impl McpClient for ScriptedClient {
        fn request(&mut self, method: &str, _params: Value) -> AiResult<Value> {
            self.calls.push(method.to_owned());
            match method {
                "initialize" => Ok(
                    json!({"protocolVersion": MCP_PROTOCOL_VERSION, "capabilities": {"tools": {}}}),
                ),
                "tools/list" => Ok(json!({"tools": self.tools.iter().map(|tool| json!({
                    "name": tool.name,
                    "description": tool.description,
                    "inputSchema": tool.input_schema
                })).collect::<Vec<_>>()})),
                "tools/call" => {
                    Ok(json!({"content": [{"type": "text", "text": "tool result text"}]}))
                }
                _ => Err(AiError::Provider("unexpected method".to_owned())),
            }
        }
        fn notify(&mut self, method: &str, _params: Value) -> AiResult<()> {
            self.calls.push(method.to_owned());
            Ok(())
        }
        fn shutdown(&mut self) -> AiResult<()> {
            self.shutdown = true;
            Ok(())
        }
    }

    struct FakeTransport {
        requests: Mutex<Vec<HttpRequest>>,
    }

    impl HttpTransport for FakeTransport {
        fn send_json(&self, request: &HttpRequest) -> AiResult<HttpResponse> {
            self.requests.lock().unwrap().push(request.clone());
            let request_body: Value = request
                .body
                .as_deref()
                .and_then(|body| serde_json::from_str(body).ok())
                .unwrap_or(Value::Null);
            let method = request_body
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("");
            let id = request_body.get("id").and_then(Value::as_u64).unwrap_or(0);
            let result = match method {
                "initialize" => {
                    json!({"protocolVersion": MCP_PROTOCOL_VERSION, "capabilities": {}})
                }
                "tools/list" => {
                    json!({"tools": [{"name": "echo", "inputSchema": {"type": "object"}}]})
                }
                _ => json!({}),
            };
            let body = if method == "initialize" {
                format!(
                    "event: message\ndata: {}",
                    json!({"jsonrpc": "2.0", "id": id, "result": result})
                )
            } else {
                json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()
            };
            Ok(HttpResponse { status: 200, body })
        }
        fn stream_lines(
            &self,
            _request: &HttpRequest,
            _on_line: &mut dyn FnMut(&str) -> bool,
        ) -> AiResult<()> {
            Ok(())
        }
    }

    fn server(id: &str, handle: &str, url: &str) -> McpServerConfig {
        McpServerConfig {
            id: id.to_owned(),
            handle: handle.to_owned(),
            name: handle.to_owned(),
            enabled: true,
            transport: McpTransport::Http {
                url: url.to_owned(),
            },
            auth: McpAuthConfig::None,
            timeout_secs: 10,
            start_timeout_secs: 10,
        }
    }

    #[test]
    fn handshake_initializes_and_lists_tools() {
        let mut client = ScriptedClient {
            calls: Vec::new(),
            tools: vec![McpTool {
                name: "search".to_owned(),
                description: "Search docs".to_owned(),
                input_schema: json!({"type": "object"}),
            }],
            shutdown: false,
        };
        let tools = handshake(&mut client).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "search");
        assert_eq!(
            client.calls,
            vec!["initialize", "notifications/initialized", "tools/list"]
        );
    }

    #[test]
    fn mcp_is_off_by_default_and_never_executes() {
        let dir = tempfile::tempdir().unwrap();
        let store = AiStore::open_memory(dir.path()).unwrap();
        let config = AiConfig::default();
        let mut manager = McpManager::new();
        let transport = Arc::new(FakeTransport {
            requests: Mutex::new(Vec::new()),
        });
        let error = manager
            .start_server(&config, &store, transport.clone(), "s")
            .unwrap_err();
        assert!(matches!(error, AiError::Unsupported(_)));
        assert!(manager.running().is_empty());
        let chat = Chat::new("c", 0);
        assert!(
            call_tool_checked(
                &mut manager,
                &config,
                &chat,
                "s",
                "t",
                json!({}),
                ToolApproval::Allow
            )
            .is_err()
        );
        assert!(manager.start_enabled(&config, &store, transport).is_empty());
    }

    #[test]
    fn http_client_posts_jsonrpc_and_parses_sse_response() {
        let transport = Arc::new(FakeTransport {
            requests: Mutex::new(Vec::new()),
        });
        let mut client = HttpMcpClient::new(
            transport.clone(),
            "https://mcp.example.com/rpc".to_owned(),
            vec![("x-api-key".to_owned(), "secret".to_owned())],
            10,
        );
        let tools = handshake(&mut client).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].url, "https://mcp.example.com/rpc");
        assert!(
            requests[0]
                .headers
                .iter()
                .any(|(name, value)| name == "x-api-key" && value == "secret")
        );
        let rpc: Value = serde_json::from_str(requests[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(rpc["jsonrpc"], "2.0");
        assert_eq!(rpc["method"], "initialize");
        assert!(
            requests[1]
                .body
                .as_deref()
                .unwrap()
                .contains("notifications/initialized")
        );
    }

    #[test]
    fn mentions_and_tool_selection_follow_trust() {
        let mut config = AiConfig::default();
        config.mcp_enabled = true;
        config.mcp_servers = vec![
            server("docs", "docs", "https://docs.example.com/rpc"),
            server("code", "code", "https://code.example.com/rpc"),
        ];
        let mut tools_by_server = BTreeMap::new();
        tools_by_server.insert(
            "docs".to_owned(),
            vec![McpTool {
                name: "search".to_owned(),
                description: String::new(),
                input_schema: json!({"type":"object"}),
            }],
        );
        tools_by_server.insert(
            "code".to_owned(),
            vec![
                McpTool {
                    name: "explain".to_owned(),
                    description: String::new(),
                    input_schema: json!({"type":"object"}),
                },
                McpTool {
                    name: "format".to_owned(),
                    description: String::new(),
                    input_schema: json!({"type":"object"}),
                },
            ],
        );
        let provider = ProviderConfig::preset(ProviderKind::OpenAi);
        let model = ModelConfig::new("gpt-4.1", 128_000, 1.0, 2.0);
        let chat = Chat::new("c", 0);
        // Default trust: AskEachChat, no selection/mention => no tools.
        assert!(
            selected_bindings(&config, &chat, &tools_by_server, &provider, &model, "hello")
                .is_empty()
        );
        // Mention offers all tools of that server.
        let bindings = selected_bindings(
            &config,
            &chat,
            &tools_by_server,
            &provider,
            &model,
            "use @docs please",
        );
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].qualified_name(), "docs__search");
        // Per-chat selection.
        let mut chat = chat;
        chat.selected_tools
            .insert("code".to_owned(), vec!["format".to_owned()]);
        let bindings = selected_bindings(&config, &chat, &tools_by_server, &provider, &model, "hi");
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].tool.name, "format");
        assert_eq!(
            approval_for(&config, &chat, "docs", "search"),
            ToolApproval::Ask
        );
        assert_eq!(
            approval_for(&config, &chat, "code", "format"),
            ToolApproval::Allow
        );
        // AlwaysAllow offers everything.
        chat.trust_override = Some(McpTrust::AlwaysAllow);
        chat.selected_tools.clear();
        let bindings = selected_bindings(&config, &chat, &tools_by_server, &provider, &model, "hi");
        assert_eq!(bindings.len(), 3);
        assert_eq!(
            approval_for(&config, &chat, "docs", "search"),
            ToolApproval::Allow
        );
        // NeverAllow offers nothing.
        chat.trust_override = Some(McpTrust::NeverAllow);
        assert!(
            selected_bindings(&config, &chat, &tools_by_server, &provider, &model, "@docs")
                .is_empty()
        );
        assert_eq!(
            approval_for(&config, &chat, "docs", "search"),
            ToolApproval::Deny
        );
    }

    #[test]
    fn tools_are_only_offered_to_tool_capable_models() {
        let mut config = AiConfig::default();
        config.mcp_enabled = true;
        config.mcp_trust = McpTrust::AlwaysAllow;
        config.mcp_servers = vec![server("docs", "docs", "https://docs.example.com/rpc")];
        let mut chat = Chat::new("c", 0);
        chat.trust_override = Some(McpTrust::AlwaysAllow);
        let mut tools_by_server = BTreeMap::new();
        tools_by_server.insert(
            "docs".to_owned(),
            vec![McpTool {
                name: "search".to_owned(),
                description: String::new(),
                input_schema: json!({"type":"object"}),
            }],
        );
        let cursor = ProviderConfig::cli_preset(crate::config::CliFlavor::Cursor);
        let model = cursor.models[0].clone();
        assert!(
            selected_bindings(&config, &chat, &tools_by_server, &cursor, &model, "@docs")
                .is_empty()
        );
        let ollama = ProviderConfig::preset(ProviderKind::Ollama);
        assert!(
            selected_bindings(
                &config,
                &chat,
                &tools_by_server,
                &ollama,
                &ollama.models[0],
                "@docs"
            )
            .is_empty()
        );
        let claude = ProviderConfig::cli_preset(crate::config::CliFlavor::Claude);
        assert_eq!(
            selected_bindings(
                &config,
                &chat,
                &tools_by_server,
                &claude,
                &claude.models[0],
                "@docs"
            )
            .len(),
            1
        );
    }

    #[test]
    fn budgets_enforce_rounds_and_calls() {
        let limits = McpLimits::default();
        assert!(check_round_budget(&limits, 0).is_ok());
        assert!(check_round_budget(&limits, limits.max_tool_rounds).is_err());
        assert!(check_round_calls(&limits, 0).is_ok());
        assert!(check_round_calls(&limits, limits.max_tool_calls_per_round).is_err());
    }

    #[test]
    fn call_requires_approval_under_ask_each_chat() {
        let mut config = AiConfig::default();
        config.mcp_enabled = true;
        let chat = Chat::new("c", 0);
        let mut manager = McpManager::new();
        let error = call_tool_checked(
            &mut manager,
            &config,
            &chat,
            "docs",
            "search",
            json!({}),
            ToolApproval::Ask,
        )
        .unwrap_err();
        assert!(error.to_string().contains("approval"));
        let error = call_tool_checked(
            &mut manager,
            &config,
            &chat,
            "docs",
            "search",
            json!({}),
            ToolApproval::Deny,
        )
        .unwrap_err();
        assert!(error.to_string().contains("denied"));
    }

    #[test]
    fn oauth_pkce_authorize_url_and_callback_parse() {
        let pair = pkce_pair().unwrap();
        assert!(pair.verifier.len() >= 43);
        assert!(!pair.challenge.is_empty());
        let mut config = AiConfig::default();
        config.mcp_enabled = true;
        config.mcp_servers.push(McpServerConfig {
            id: "remote".to_owned(),
            handle: "remote".to_owned(),
            name: "Remote".to_owned(),
            enabled: true,
            transport: McpTransport::Http {
                url: "https://mcp.example.com/rpc".to_owned(),
            },
            auth: McpAuthConfig::OAuth {
                auth_url: "https://auth.example.com/authorize".to_owned(),
                token_url: "https://auth.example.com/token".to_owned(),
                client_id: "client".to_owned(),
                scopes: vec!["mcp:tools".to_owned()],
                redirect_port: 43123,
            },
            timeout_secs: 30,
            start_timeout_secs: 30,
        });
        let server = &config.mcp_servers[0];
        let url = build_authorize_url(server, "state123", &pair.challenge).unwrap();
        assert!(url.contains("response_type=code"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A43123%2Fcallback"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("scope=mcp%3Atools"));
        assert_eq!(
            parse_oauth_callback("code=abc&state=state123", "state123").unwrap(),
            "abc"
        );
        assert!(parse_oauth_callback("code=abc&state=wrong", "state123").is_err());
        assert!(parse_oauth_callback("error=denied&state=state123", "state123").is_err());
        let now = now_secs();
        let token =
            parse_oauth_token("{\"access_token\":\"tok\",\"expires_in\":3600}", now).unwrap();
        assert_eq!(token.access_token, "tok");
        assert_eq!(token.expires_at, now + 3600);
        // Auth header uses stored token.
        let dir = tempfile::tempdir().unwrap();
        let store = AiStore::open_memory(dir.path()).unwrap();
        store_oauth_token(&store, server, &token).unwrap();
        let headers = auth_headers(server, &store).unwrap();
        assert_eq!(
            headers[0],
            ("authorization".to_owned(), "Bearer tok".to_owned())
        );
    }

    #[test]
    fn oauth_loopback_callback_receives_code() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let handle =
            std::thread::spawn(move || wait_for_oauth_callback(port, "st", Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(150));
        // Connect and send a request like a browser redirect.
        if let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            use std::io::Write as _;
            let _ = stream
                .write_all(b"GET /callback?code=xyz&state=st HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
            let code = handle.join().unwrap().unwrap();
            assert_eq!(code, "xyz");
        }
    }

    #[test]
    fn auth_headers_require_vault_secret_and_bind_url() {
        let dir = tempfile::tempdir().unwrap();
        let store = AiStore::open_memory(dir.path()).unwrap();
        let mut srv = server("remote", "remote", "https://mcp.example.com/rpc");
        srv.auth = McpAuthConfig::Header {
            name: "x-api-key".to_owned(),
            secret_alias: None,
        };
        assert!(auth_headers(&srv, &store).is_err());
        store.set_mcp_secret(&srv, "secret-key").unwrap();
        let headers = auth_headers(&srv, &store).unwrap();
        assert_eq!(
            headers,
            vec![("x-api-key".to_owned(), "secret-key".to_owned())]
        );
        srv.transport = McpTransport::Http {
            url: "https://other.example.com/rpc".to_owned(),
        };
        assert!(auth_headers(&srv, &store).is_err());
    }

    #[test]
    fn stdio_client_times_out_and_cleans_up() {
        #[cfg(windows)]
        let command = "cmd";
        #[cfg(not(windows))]
        let command = "sh";
        #[cfg(windows)]
        let args = vec!["/C".to_owned(), "ping -n 10 127.0.0.1 > NUL".to_owned()];
        #[cfg(not(windows))]
        let args = vec!["-c".to_owned(), "sleep 10".to_owned()];
        let started = Instant::now();
        let result = StdioMcpClient::spawn(command, &args, &BTreeMap::new(), 1, 1);
        if let Ok(mut client) = result {
            let error = client.request("initialize", json!({})).unwrap_err();
            assert!(error.to_string().contains("timed out"));
            assert!(started.elapsed() < Duration::from_secs(6));
            client.shutdown().unwrap();
        }
    }

    #[test]
    fn tool_result_is_truncated_and_failure_summarized() {
        let long = "x".repeat(200);
        assert!(truncate_bytes(&long, 50).contains("truncated"));
        assert!(summarize_failure("first line\nsecond").len() <= 160);
        let binding = McpToolBinding {
            server_id: "s".to_owned(),
            server_handle: "docs".to_owned(),
            server_name: "Docs".to_owned(),
            tool: McpTool {
                name: "search".to_owned(),
                description: String::new(),
                input_schema: json!({}),
            },
        };
        let record = tool_record(
            "id",
            &binding,
            "{}",
            &Err(AiError::Provider("boom".to_owned())),
            12,
        );
        assert_eq!(record.status, ToolCallStatus::Failed);
        assert_eq!(record.summary.as_deref(), Some("provider error: boom"));
    }
}
