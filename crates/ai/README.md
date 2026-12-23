# AI, MCP and Quick Actions

This document records the design decisions behind the `ansa-ai` crate and the
AI / Quick Actions surfaces in Settings, the palette and their windows. Every
feature is **off by default**.

## Storage and privacy

- **Sealed config**: `<profile>/ai/config.sealed.json`, sealed through the vault
  (`ai-config` context). Contains providers, models, MCP servers and Quick
  Actions configuration. Not stored in `ansa.sqlite`, therefore excluded from
  database backups.
- **Sealed chats**: `<profile>/ai/chats/<id>.sealed.json`, one file per chat.
  Empty chats are never written. Retention presets (7 days, 30 days, 3 months,
  Forever) are applied on load; pinned chats never expire. While AI is disabled
  no history is read or created.
- **Secrets**: API keys, web-search keys and MCP header/OAuth credentials are
  vault secrets (`ansa-ai-*` aliases). Each key record embeds a SHA-256
  fingerprint of the normalized base URL and is rejected if the URL changed.
- **Logs/exports**: logs never contain prompts, keys or chat bodies. Markdown
  export is explicit user action and writes to `<profile>/ai/exports/`.

## Providers

| Kind | Transport | Models | Attachments | Tools |
|---|---|---|---|---|
| OpenAI | `/chat/completions` SSE | GPT-4.1/o3/o4 presets, listable | images (no PDF) | yes |
| Anthropic | `/messages` SSE | Claude presets | images + PDF | yes |
| Gemini | `:streamGenerateContent` SSE | Gemini 2.5 presets | images + PDF | yes |
| OpenRouter | OpenAI-compatible | preset catalogue | images/PDF by model | yes |
| OpenAI-compatible | `/chat/completions` | user-added or listed | text only by default | yes |
| Ollama (on-device) | localhost OpenAI-compatible | llama3.2/qwen2.5/llava presets | images for vision models | no by default |

Base URLs require HTTPS except loopback (`localhost`, `127.0.0.0/8`, `::1`),
where HTTP is allowed. Keys are optional only for loopback providers. Extra
headers may not override credential/transport headers (`Authorization`,
`Host`, `Content-Length`, `Cookie`, `x-api-key`, `x-goog-api-key`, etc.).

**On-device on Windows:** Ansa uses **Ollama / any localhost OpenAI-compatible
server** rather than Windows AI APIs or Foundry Local. Windows AI (Windows ML /
Windows AI Foundry) requires Copilot+ NPU hardware and an app-model build chain
Ansa does not bundle; Foundry Local is a separate runtime with its own model
catalog and licensing. Ollama works on any Windows machine and is also the
local option on macOS and Linux. If no local runtime is installed the preset
simply reports a connection failure; no cloud fallback is used.

**CLI providers:** Codex, Claude, Grok, OpenCode and Cursor are detected on
PATH (or a custom command path), with a bounded `--version` probe and a
best-effort sign-in state from environment variables and known config files.
Each reply runs in an ephemeral directory that is deleted afterwards. Defaults
disable built-in tools/shell/restricted files, deny MCP, and force Cursor's Ask
mode. MCP tools are only offered to API providers and the Codex/Claude CLI
adapters.

## Quick AI (palette) and AI Chat

- Commands appear only while AI is enabled (`Ask AI`, `AI Chat`, Quick Action
  commands). Typing `ai ...` or `ask ...` opens Quick AI with the remainder.
  Search results also include `Use “<query>” with <model>` fallback rows for the
  enabled models; choosing one opens Quick AI with that model and sends the query.
- Quick AI reuses the palette search field as the message box. Enter/Tab sends;
  streaming replies render above with Markdown, LaTeX (`$…$`, `\(…\)`, block
  `$$…$$` / `\[…\]`), link-source list, citations, suggestions and tool rows.
- Actions popup (Ctrl+K): Stop/Send, Continue, New chat, Regenerate, Copy last,
  Remove attachments, Chat History, Model switch (Ctrl+P), Reasoning effort,
  Attach Files (native dialog), Web search toggle, MCP trust override.
- Attachments: pasted clipboard images/file lists, drag-drop on the message
  surface, or `+ → Attach Files…`. Capabilities are checked up front and
  refused before any request; images are downscaled to ≤1568 px; text files are
  injected into the message.
- AI Chat window: sidebar grouped by day, pin/rename/copy/export Markdown/delete,
  per-chat model, context/token/cost meter, reopen-recent setting (2/5/10/30 min
  or Never), and streaming replies are saved when the window closes.

## MCP

- Transports: HTTP (HTTPS required; HTTP on loopback) or local command with
  args/env. Auth: None, Header credential (vault), or OAuth with PKCE S256 and a
  loopback callback on `127.0.0.1:<port>`; token stored in the vault.
- Lifecycle: Start/Stop/Test Connection (tool count) from Settings.
- Trust: Ask Each Chat (tools require per-chat selection or `@handle` mention;
  unapproved calls are refused), Always Allow, Never Allow. Per-chat tool
  selection is stored on the chat. Rounds and result size are bounded
  (defaults 8 rounds, 64 KiB result, 8 calls/round, 20 s start / 5 s stop).
- `@handle` mentions in a message enable that server's tools under Ask Each
  Chat. Inline tool rows show running/spinner, approval-required and failure
  summaries; results are truncated to the configured size.

## Quick Actions

- Off by default (Settings → Quick Actions). Global shortcuts are registered
  per enabled action; launcher commands are added to search. Selection capture
  is serialized so only one action runs at a time.
- Built-ins: Fix Grammar (Replace), Rewrite (Preview), Translate (Preview),
  Summarize (Panel). Prompts are editable and restorable to defaults. Custom
  actions support name/icon/prompt/shortcut/output. Each action can use the
  shared Quick Actions model or its own model and reasoning effort.
- Floating preview panel streams the result with diff highlighting
  (deletions red, insertions highlighted), Copy / Replace / Esc, cancel while
  streaming. Replace uses the captured insertion target; on failure the result
  is copied to the clipboard and the panel explains the fallback.
- Translate engine: `Model` (default) or `Local Ollama`. There is no
  assumption of a Windows offline translation pack, so the local-only claim is
  only made when an enabled local Ollama model is selected.

### Selection capture by OS

- **Windows**: UI Automation `TextPattern` on the focused element; falls back to
  saving clipboard text, sending Ctrl+C, reading the new selection and
  restoring the clipboard. Password fields (UIA `IsPassword`, `ES_PASSWORD`
  edit controls) and secure input desktops are excluded.
- **macOS**: Accessibility `AXUIElement` selected text; `AXSecureTextField` and
  Secure Event Input are excluded; fallback Cmd+C via CoreGraphics with
  clipboard restore. Requires Accessibility permission.
- **Linux**: X11 PRIMARY selection first, then XTest Ctrl+C with clipboard
  restore. Wayland has no background selection capture and is reported as
  unsupported.
