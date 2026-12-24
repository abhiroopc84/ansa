//! Settings panes for AI and Quick Actions.

use ansa_ai::config::{
    BuiltinAction, McpAuthConfig, McpTransport, McpTrust, ProviderKind, QuickActionOutput,
    TranslateEngine,
};
use rune::{Cursor, El, col, el, icon, row, text, text_input};

use crate::Launcher;
use crate::ai;
use crate::icons::Icon;
use crate::platform_ui;
use crate::theme::{CONTROL_RADIUS, Theme};
use crate::views::ai::{button, mono, sans};

fn card(children: Vec<El>, t: &Theme) -> El {
    let mut c = col()
        .w_full()
        .padding(14.0)
        .gap(8.0)
        .radius(crate::theme::CARD_RADIUS)
        .continuous_corners()
        .fill(t.surface)
        .border(1.0, t.border);
    for child in children {
        c = c.child(child);
    }
    c
}

fn section_title(title: &str, subtitle: &str, t: &Theme) -> El {
    col()
        .w_full()
        .gap(2.0)
        .child(text(title.to_owned()).font(sans(20.0, 650.0)).color(t.text))
        .child(
            text(subtitle.to_owned())
                .font(sans(12.5, 450.0))
                .color(t.muted_text)
                .wrap(),
        )
}

fn toggle_row<F>(
    key: impl Into<String>,
    title: impl Into<String>,
    detail: impl Into<String>,
    on: bool,
    t: &Theme,
    f: F,
) -> El
where
    F: Fn(&mut Launcher, &mut rune::Tx) + 'static,
{
    let title = title.into();
    let detail = detail.into();
    let mut text_col = col().grow(1.0).min_w(0.0).gap(1.0).justify_center().child(
        text(title.clone())
            .font(sans(13.0, 500.0).lh(18.0))
            .color(t.text),
    );
    if !detail.is_empty() {
        text_col = text_col.child(
            text(detail.clone())
                .font(sans(11.0, 450.0).lh(16.0))
                .color(t.muted_text)
                .wrap(),
        );
    }
    row()
        .key(key.into())
        .role("switch")
        .label(title)
        .checked(on)
        .focusable(true)
        .hit()
        .w_full()
        .min_h(44.0)
        .px(10.0)
        .py(6.0)
        .gap(10.0)
        .items_center()
        .radius(9.0)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut rune::Tx| f(s, tx))
        .child(text_col)
        .child({
            let track = row()
                .size(36.0, 20.0)
                .padding(2.0)
                .radius(10.0)
                .fill(if on { t.accent } else { t.surface_raised })
                .items_center();
            let track = if on {
                track.justify_end()
            } else {
                track.justify_start()
            };
            track.child(el().size(16.0, 16.0).radius(8.0).fill(if on {
                t.on_accent
            } else {
                t.muted_text
            }))
        })
}

fn action_row<F>(
    key: impl Into<String>,
    title: impl Into<String>,
    value: impl Into<String>,
    t: &Theme,
    f: F,
) -> El
where
    F: Fn(&mut Launcher, &mut rune::Tx) + 'static,
{
    let title = title.into();
    let value = value.into();
    row()
        .key(key.into())
        .role("button")
        .label(title.clone())
        .focusable(true)
        .hit()
        .w_full()
        .min_h(40.0)
        .px(10.0)
        .py(5.0)
        .gap(10.0)
        .items_center()
        .radius(9.0)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut rune::Tx| f(s, tx))
        .child(
            text(title)
                .font(sans(13.0, 500.0).lh(18.0))
                .color(t.text)
                .grow(1.0),
        )
        .child(
            text(value)
                .font(mono(11.0, 500.0).lh(18.0))
                .color(t.muted_text)
                .truncate()
                .max_w(280.0),
        )
        .child(icon(Icon::Right.rune(), 14.0).color(t.faint))
}

fn status_line(label: impl Into<String>, value: impl Into<String>, t: &Theme) -> El {
    row()
        .w_full()
        .min_h(32.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .child(
            text(label.into())
                .font(sans(12.5, 500.0))
                .color(t.muted_text)
                .w(150.0),
        )
        .child(
            text(value.into())
                .font(mono(11.0, 450.0))
                .color(t.text)
                .truncate()
                .grow(1.0),
        )
}

fn field_input(s: &Launcher, key: &str, placeholder: &str, multiline: bool, t: &Theme) -> El {
    let edit =
        s.ai.fields
            .get(key)
            .unwrap_or_else(|| panic!("AI settings field {key:?} must be prepared before render"));
    let key_owned = key.to_owned();
    let mut input = text_input(edit, sans(12.5, 450.0).lh(18.0))
        .key(format!("ai-field-{key}"))
        .label(placeholder.to_owned())
        .grow(1.0)
        .min_h(if multiline { 74.0 } else { 34.0 })
        .px(10.0)
        .py(7.0)
        .radius(CONTROL_RADIUS)
        .fill(t.field)
        .border(1.0, t.border)
        .color(t.text)
        .placeholder(placeholder.to_owned(), t.muted_text)
        .on_edit(move |s: &mut Launcher| {
            s.ai.fields
                .get_mut(&key_owned)
                .expect("prepared AI settings field")
        })
        .on_input_change(|s: &mut Launcher, _tx: &mut rune::Tx| {
            s.ai.editing = true;
        });
    if !multiline {
        input = input.single_line();
    }
    input
}

fn masked_preview(value: &str, t: &Theme) -> El {
    let count = value.chars().count().clamp(8, 48);
    row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(CONTROL_RADIUS)
        .fill(t.field)
        .border(1.0, t.border)
        .child(
            text("•".repeat(count))
                .font(mono(11.0, 500.0))
                .color(t.muted_text),
        )
}

fn key_status_label(s: &Launcher, provider: &ansa_ai::ProviderConfig) -> &'static str {
    match s
        .ai
        .store
        .as_ref()
        .map(|store| store.provider_key_status(provider))
    {
        Some(ansa_ai::KeyStatus::Bound) => "Stored in vault",
        Some(ansa_ai::KeyStatus::BaseUrlMismatch) => "Key bound to a different base URL — re-enter",
        _ => "Not set",
    }
}

pub(crate) fn ai_settings_view(s: &Launcher, t: &Theme) -> El {
    let config = &s.ai.config;
    let mut pane = col().w_full().gap(12.0);

    let mut master = vec![toggle_row(
        "ai-enable",
        "Enable AI",
        "Off by default. While off, no AI commands are registered and no chat history is created.",
        config.enabled,
        t,
        |s, _tx| s.ai_toggle_enabled(),
    )];
    if config.enabled {
        master.push(toggle_row(
            "ai-web-search",
            "Web search",
            "Opt-in. Sends your query to the configured search engine and cites results. Off by default.",
            config.web_search,
            t,
            |s, _tx| s.ai_toggle_web_search(),
        ));
        if config.web_search {
            master.push(action_row(
                "ai-search-engine",
                "Search engine",
                format!(
                    "{} · {}",
                    config.search.engine.label(),
                    if config.search.engine.requires_key() {
                        "API key"
                    } else {
                        "endpoint"
                    }
                ),
                t,
                |s, _tx| {
                    s.ai_cycle_search_engine();
                },
            ));
            master.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .child(field_input(
                        s,
                        "ai.search_endpoint",
                        "Search endpoint URL",
                        false,
                        t,
                    ))
                    .child(button(
                        "ai-save-search-endpoint",
                        "Save endpoint",
                        false,
                        t,
                        |s, _tx| {
                            s.ai.config.search.endpoint = s.ai_field_clone("ai.search_endpoint");
                            if s.ai_commit() {
                                s.ai.settings_notice = Some("Search endpoint saved".to_owned());
                            }
                        },
                    )),
            );
            if config.search.engine.requires_key() {
                let status = match s
                    .ai
                    .store
                    .as_ref()
                    .map(|store| store.search_key_status(&config.search))
                {
                    Some(ansa_ai::KeyStatus::Bound) => "Stored in vault",
                    Some(ansa_ai::KeyStatus::BaseUrlMismatch) => {
                        "Bound to a different endpoint — re-enter"
                    }
                    _ => "Not set",
                };
                master.push(status_line("Search API key", status, t));
                master.push(
                    row()
                        .w_full()
                        .gap(6.0)
                        .items_center()
                        .child(field_input(
                            s,
                            "ai.search_key",
                            "Paste search API key (stored in vault)",
                            false,
                            t,
                        ))
                        .child(button(
                            "ai-save-search-key",
                            "Save key",
                            false,
                            t,
                            |s, _tx| s.ai_save_search_key(),
                        ))
                        .child(button(
                            "ai-remove-search-key",
                            "Remove",
                            false,
                            t,
                            |s, _tx| {
                                if let Some(store) = s.ai.store.as_ref() {
                                    let _ = store.remove_search_key(&mut s.ai.config);
                                    let _ = s.ai_store_save();
                                }
                            },
                        )),
                );
            }
        }
        master.push(toggle_row(
            "ai-mcp",
            "MCP servers",
            "Off by default. Tools are only offered to API/Codex/Claude-capable models.",
            config.mcp_enabled,
            t,
            |s, _tx| s.ai_toggle_mcp(),
        ));
    }
    pane = pane.child(section_title(
        "AI",
        "Providers, models, chat behavior, web search and MCP.",
        t,
    ));
    pane = pane.child(card(master, t));
    if let Some(error) = &s.ai.error {
        pane = pane.child(
            text(error.clone())
                .font(sans(11.5, 500.0))
                .color(t.danger)
                .wrap(),
        );
    }
    if let Some(error) =
        s.ai.settings_error
            .as_ref()
            .or(s.ai.settings_notice.as_ref())
    {
        let color = if s.ai.settings_error.is_some() {
            t.danger
        } else {
            t.muted_text
        };
        pane = pane.child(
            text(error.clone())
                .font(sans(11.5, 500.0))
                .color(color)
                .wrap(),
        );
    }
    if !config.enabled {
        return pane;
    }

    // Chat behavior & system prompt.
    let mut chat_card = vec![
        toggle_row(
            "ai-suggested-replies",
            "Suggested replies",
            "Show follow-up suggestions under replies.",
            config.suggested_replies,
            t,
            |s, _tx| {
                s.ai.config.suggested_replies = !s.ai.config.suggested_replies;
                s.ai_commit();
            },
        ),
        toggle_row(
            "ai-system-enabled",
            "System prompt",
            "Send custom instructions and the location note to models.",
            config.system_prompt_enabled,
            t,
            |s, _tx| {
                s.ai.config.system_prompt_enabled = !s.ai.config.system_prompt_enabled;
                s.ai_commit();
            },
        ),
        toggle_row(
            "ai-location-note",
            "Include location note",
            "Add the note below to the system prompt.",
            config.include_location_note,
            t,
            |s, _tx| {
                s.ai.config.include_location_note = !s.ai.config.include_location_note;
                s.ai_commit();
            },
        ),
    ];
    let prompt_summary = config.system_prompt().unwrap_or_default();
    if s.ai.reveal_prompt {
        chat_card.push(row().w_full().justify_end().child(button(
            "ai-hide-prompt",
            "Hide system prompt",
            false,
            t,
            |s, _tx| {
                s.ai.reveal_prompt = false;
            },
        )));
        chat_card.push(
            row()
                .w_full()
                .gap(6.0)
                .items_start()
                .child(
                    col().w(120.0).pt(8.0).child(
                        text("Instructions")
                            .font(sans(11.5, 500.0))
                            .color(t.muted_text),
                    ),
                )
                .child(field_input(
                    s,
                    "ai.custom_instructions",
                    "Custom instructions (Markdown/LaTeX)",
                    true,
                    t,
                )),
        );
        chat_card.push(
            row()
                .w_full()
                .gap(6.0)
                .items_start()
                .child(
                    col().w(120.0).pt(8.0).child(
                        text("Location note")
                            .font(sans(11.5, 500.0))
                            .color(t.muted_text),
                    ),
                )
                .child(field_input(
                    s,
                    "ai.location_note",
                    "e.g. Europe/Berlin · metric units",
                    false,
                    t,
                )),
        );
        chat_card.push(row().w_full().justify_end().child(button(
            "ai-save-prompt",
            "Save prompt",
            true,
            t,
            |s, _tx| {
                s.ai.config.custom_instructions = s.ai_field_clone("ai.custom_instructions");
                s.ai.config.location_note = s.ai_field_clone("ai.location_note");
                if s.ai_commit() {
                    s.ai.settings_notice = Some("System prompt saved".to_owned());
                }
            },
        )));
    } else {
        chat_card.push(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(masked_preview(&prompt_summary, t))
                .child(button("ai-reveal-prompt", "Reveal", false, t, |s, _tx| {
                    s.ai.reveal_prompt = true;
                })),
        );
    }
    pane = pane.child(card(chat_card, t));

    // History.
    let mut history_card = vec![
        action_row(
            "ai-retention",
            "Chat history retention",
            config.retention.label(),
            t,
            |s, _tx| s.ai_cycle_retention(),
        ),
        action_row(
            "ai-reopen",
            "Reopen recent chat for",
            config.reopen_recent.label(),
            t,
            |s, _tx| s.ai_cycle_reopen(),
        ),
        status_line(
            "Storage",
            "Vault-sealed files under profile/ai (never in database backups)",
            t,
        ),
    ];
    history_card.push(button(
        "ai-clear-history",
        "Clear chat history",
        false,
        t,
        |s, _tx| {
            if let Some(store) = s.ai.store.as_ref() {
                let _ = store.clear_chats();
            }
            s.ai.chat.chats.clear();
            s.ai.chat.selected = None;
            s.ai.quick.chat = ansa_ai::chat::Chat::new(ai::new_chat_id(), ansa_ai::store::now_ms());
            s.ai.settings_notice = Some("Chat history cleared".to_owned());
        },
    ));
    pane = pane.child(card(history_card, t));

    // Model routing.
    let default_label = config
        .default_model
        .as_ref()
        .and_then(|reference| config.resolve_model(reference))
        .map(|(provider, model)| format!("{} · {}", provider.name, model.label))
        .unwrap_or_else(|| "First enabled model".to_owned());
    let quick_label = config
        .action_models
        .get("quick-ai")
        .and_then(|reference| config.resolve_model(reference))
        .map(|(provider, model)| format!("{} · {}", provider.name, model.label))
        .unwrap_or_else(|| "Follow default".to_owned());
    pane = pane.child(card(
        vec![
            action_row(
                "ai-default-model",
                "Default model",
                default_label,
                t,
                |s, _tx| {
                    s.ai_cycle_default_model(false);
                },
            ),
            action_row(
                "ai-quick-model",
                "Quick AI model",
                quick_label,
                t,
                |s, _tx| {
                    let models = s.ai_available_models();
                    let current = s.ai.config.action_models.get("quick-ai").cloned();
                    let index =
                        current.and_then(|current| models.iter().position(|(m, _)| *m == current));
                    let next = match index {
                        None => models.first().map(|(m, _)| m.clone()),
                        Some(index) if index + 1 < models.len() => {
                            Some(models[index + 1].0.clone())
                        }
                        Some(_) => None,
                    };
                    match next {
                        Some(reference) => {
                            s.ai.config
                                .action_models
                                .insert("quick-ai".to_owned(), reference);
                        }
                        None => {
                            s.ai.config.action_models.remove("quick-ai");
                        }
                    }
                    s.ai_commit();
                },
            ),
            action_row(
                "ai-default-reasoning",
                "Reasoning effort",
                config.reasoning_effort.label(),
                t,
                |s, _tx| s.ai_cycle_reasoning(),
            ),
        ],
        t,
    ));

    // Providers.
    pane = pane.child(
        text("Providers & models")
            .font(sans(14.0, 600.0))
            .color(t.text),
    );
    for provider in &config.providers {
        let provider_id = provider.id.clone();
        let mut rows = vec![toggle_row(
            format!("ai-provider-{}", provider.id),
            format!("{} · {}", provider.name, provider.kind.label()),
            if provider.kind == ProviderKind::Cli {
                "CLI provider · runs in an ephemeral per-reply session directory".to_owned()
            } else {
                format!("Endpoint {}", provider.base_url)
            },
            provider.enabled,
            t,
            move |s, _tx| s.ai_toggle_provider(&provider_id),
        )];
        if !provider.enabled {
            pane = pane.child(card(rows, t));
            continue;
        }
        rows.push(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(field_input(
                    s,
                    &format!("provider:{}:name", provider.id),
                    "Display name",
                    false,
                    t,
                ))
                .child(button(
                    format!("ai-save-provider-{}", provider.id),
                    "Save",
                    false,
                    t,
                    {
                        let id = provider.id.clone();
                        move |s, _tx| s.ai_save_provider_fields(&id)
                    },
                )),
        );
        if provider.kind == ProviderKind::Cli {
            let readiness = s.ai.cli_readiness.get(&provider.id);
            let flavor = provider
                .cli
                .as_ref()
                .map(|cli| cli.flavor)
                .unwrap_or(ansa_ai::CliFlavor::Codex);
            rows.push(status_line(
                format!("{} CLI", flavor.label()),
                readiness
                    .map(|readiness| readiness.summary())
                    .unwrap_or_else(|| "Not detected".to_owned()),
                t,
            ));
            if let Some(readiness) = readiness {
                rows.push(
                    text(readiness.detail.clone())
                        .font(mono(10.0, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                );
            }
            rows.push(row().w_full().gap(6.0).items_center().child(field_input(
                s,
                &format!("provider:{}:cli_command", provider.id),
                "Custom command path (optional)",
                false,
                t,
            )));
            rows.push(row().w_full().gap(6.0).items_center().child(field_input(
                s,
                &format!("provider:{}:cli_env", provider.id),
                "Env vars: KEY=value;OTHER=value",
                false,
                t,
            )));
            rows.push(button(
                format!("ai-save-cli-{}", provider.id),
                "Save CLI settings",
                false,
                t,
                {
                    let id = provider.id.clone();
                    move |s, _tx| s.ai_save_provider_fields(&id)
                },
            ));
            if let Some(cli) = provider.cli.as_ref() {
                let rid = provider.id.clone();
                rows.push(toggle_row(
                    format!("ai-cli-tools-{}", provider.id),
                    "Disable built-in tools",
                    "Removes tool access from the CLI invocation.",
                    cli.restrictions.disable_tools,
                    t,
                    {
                        let id = rid.clone();
                        move |s, _tx| s.ai_toggle_cli_restriction(&id, "tools")
                    },
                ));
                rows.push(toggle_row(
                    format!("ai-cli-shell-{}", provider.id),
                    "Disable shell",
                    "Blocks shell execution (read-only sandbox / plan mode).",
                    cli.restrictions.disable_shell,
                    t,
                    {
                        let id = rid.clone();
                        move |s, _tx| s.ai_toggle_cli_restriction(&id, "shell")
                    },
                ));
                rows.push(toggle_row(
                    format!("ai-cli-files-{}", provider.id),
                    "Restrict files",
                    "Runs inside an ephemeral per-reply directory.",
                    cli.restrictions.restrict_files,
                    t,
                    {
                        let id = rid.clone();
                        move |s, _tx| s.ai_toggle_cli_restriction(&id, "files")
                    },
                ));
                if flavor == ansa_ai::CliFlavor::Cursor {
                    rows.push(toggle_row(
                        format!("ai-cli-ask-{}", provider.id),
                        "Cursor Ask mode",
                        "Forces --mode ask (read-only).",
                        cli.restrictions.cursor_ask_mode,
                        t,
                        {
                            let id = rid.clone();
                            move |s, _tx| s.ai_toggle_cli_restriction(&id, "cursor")
                        },
                    ));
                }
                rows.push(toggle_row(
                    format!("ai-cli-mcp-{}", provider.id),
                    "Deny MCP",
                    "Removes MCP server configuration from the CLI.",
                    cli.restrictions.deny_mcp,
                    t,
                    {
                        let id = rid.clone();
                        move |s, _tx| s.ai_toggle_cli_restriction(&id, "mcp")
                    },
                ));
            }
            rows.push(
                text("Each reply runs with your environment plus configured env vars; chat/session files created per reply are removed afterwards.")
                    .font(mono(10.0, 450.0))
                    .color(t.faint)
                    .wrap(),
            );
        } else {
            let key_label = key_status_label(s, provider);
            rows.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .child(field_input(
                        s,
                        &format!("provider:{}:base_url", provider.id),
                        "Base URL (HTTPS; HTTP only for loopback)",
                        false,
                        t,
                    ))
                    .child(button(
                        format!("ai-save-base-{}", provider.id),
                        "Save URL",
                        false,
                        t,
                        {
                            let id = provider.id.clone();
                            move |s, _tx| s.ai_save_provider_fields(&id)
                        },
                    )),
            );
            rows.push(status_line("API key", key_label, t));
            rows.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .child(field_input(
                        s,
                        &format!("provider:{}:key", provider.id),
                        "Paste API key (vault, bound to base URL)",
                        false,
                        t,
                    ))
                    .child(button(
                        format!("ai-save-key-{}", provider.id),
                        "Save key",
                        false,
                        t,
                        {
                            let id = provider.id.clone();
                            move |s, _tx| s.ai_save_provider_key(&id)
                        },
                    ))
                    .child(button(
                        format!("ai-remove-key-{}", provider.id),
                        "Remove",
                        false,
                        t,
                        {
                            let id = provider.id.clone();
                            move |s, _tx| s.ai_remove_provider_key(&id)
                        },
                    )),
            );
            rows.push(field_input(
                s,
                &format!("provider:{}:headers", provider.id),
                "Extra headers: Name: value;Other: value",
                false,
                t,
            ));
            rows.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .child(button(
                        format!("ai-list-models-{}", provider.id),
                        if s.ai.list_pending.as_deref() == Some(provider.id.as_str()) {
                            "Listing…"
                        } else {
                            "List models with key"
                        },
                        false,
                        t,
                        {
                            let id = provider.id.clone();
                            move |s, _tx| s.ai_list_models(&id)
                        },
                    ))
                    .child(field_input(
                        s,
                        &format!("provider:{}:model_new", provider.id),
                        "Add model id",
                        false,
                        t,
                    ))
                    .child(button(
                        format!("ai-add-model-{}", provider.id),
                        "Add model",
                        false,
                        t,
                        {
                            let id = provider.id.clone();
                            move |s, _tx| s.ai_add_provider_model(&id)
                        },
                    )),
            );
            rows.push(
                text("Models (toggle to enable in pickers)")
                    .font(mono(10.0, 500.0))
                    .color(t.faint),
            );
            for model in &provider.models {
                let pid = provider.id.clone();
                let mid = model.id.clone();
                let caption = format!(
                    "{} · {} ctx · ${}/M in · ${}/M out{}",
                    model.id,
                    model.context_window,
                    model.input_cost_per_million,
                    model.output_cost_per_million,
                    if model.reasoning_levels.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " · reasoning: {}",
                            model
                                .reasoning_levels
                                .iter()
                                .map(|level| format!("{level:?}"))
                                .collect::<Vec<_>>()
                                .join("/")
                        )
                    }
                );
                rows.push(toggle_row(
                    format!("ai-model-{}-{}", provider.id, model.id),
                    model.label.clone(),
                    caption,
                    model.enabled,
                    t,
                    move |s, _tx| s.ai_toggle_provider_model(&pid, &mid),
                ));
            }
            if provider.allow_missing_key && provider.is_loopback() {
                rows.push(
                    text("On-device / local endpoint: no API key required (Ollama or any localhost OpenAI-compatible server).")
                        .font(mono(10.0, 450.0))
                        .color(t.faint)
                        .wrap(),
                );
            } else {
                rows.push(
                    text("Keys stay in the OS vault and never enter preferences, logs or backups. Changing the base URL invalidates the stored key until re-entered.")
                        .font(mono(10.0, 450.0))
                        .color(t.faint)
                        .wrap(),
                );
            }
        }
        pane = pane.child(card(rows, t));
    }

    if config.mcp_enabled {
        pane = pane.child(text("MCP").font(sans(14.0, 600.0)).color(t.text));
        let mut mcp_cards = vec![card(
            vec![
                action_row(
                    "ai-mcp-trust",
                    "Trust model",
                    match config.mcp_trust {
                        McpTrust::AskEachChat => "Ask Each Chat",
                        McpTrust::AlwaysAllow => "Always Allow",
                        McpTrust::NeverAllow => "Never Allow",
                    },
                    t,
                    |s, _tx| s.ai_cycle_mcp_trust(),
                ),
                action_row(
                    "ai-mcp-rounds",
                    "Max tool rounds",
                    format!("{} per message", config.mcp_limits.max_tool_rounds),
                    t,
                    |s, _tx| s.ai_cycle_mcp_rounds(),
                ),
                action_row(
                    "ai-mcp-size",
                    "Max tool result",
                    format!("{} bytes", config.mcp_limits.max_tool_result_bytes),
                    t,
                    |s, _tx| s.ai_cycle_mcp_result_size(),
                ),
            ],
            t,
        )];
        for server in &config.mcp_servers {
            let sid = server.id.clone();
            let mut server_rows = vec![toggle_row(
                format!("mcp-enable-{}", server.id),
                format!("@{}", server.handle),
                format!(
                    "{} · {}",
                    server.name,
                    match &server.transport {
                        McpTransport::Http { url } => url.clone(),
                        McpTransport::Command { command, .. } => format!("command {command}"),
                    }
                ),
                server.enabled,
                t,
                move |s, _tx| s.ai_toggle_mcp_server(&sid),
            )];
            if server.enabled {
                server_rows.push(
                    row()
                        .w_full()
                        .gap(6.0)
                        .items_center()
                        .child(field_input(
                            s,
                            &format!("mcp:{}:name", server.id),
                            "Name",
                            false,
                            t,
                        ))
                        .child(field_input(
                            s,
                            &format!("mcp:{}:handle", server.id),
                            "Handle (for @handle)",
                            false,
                            t,
                        )),
                );
                match &server.transport {
                    McpTransport::Http { .. } => {
                        server_rows.push(row().w_full().gap(6.0).items_center().child(
                            field_input(
                                s,
                                &format!("mcp:{}:url", server.id),
                                "HTTPS URL (HTTP allowed on loopback)",
                                false,
                                t,
                            ),
                        ));
                        server_rows.push(row().w_full().gap(6.0).items_center().child(
                            field_input(
                                s,
                                &format!("mcp:{}:oauth_auth", server.id),
                                "OAuth authorize URL (optional)",
                                false,
                                t,
                            ),
                        ));
                        server_rows.push(row().w_full().gap(6.0).items_center().child(
                            field_input(
                                s,
                                &format!("mcp:{}:oauth_token", server.id),
                                "OAuth token URL",
                                false,
                                t,
                            ),
                        ));
                        server_rows.push(row().w_full().gap(6.0).items_center().child(
                            field_input(
                                s,
                                &format!("mcp:{}:client_id", server.id),
                                "OAuth client id",
                                false,
                                t,
                            ),
                        ));
                        server_rows.push(
                            text("Save server with all three OAuth fields to switch to OAuth (loopback callback 127.0.0.1:53682). Leave empty to keep the current auth mode.")
                                .font(mono(10.0, 450.0))
                                .color(t.faint)
                                .wrap(),
                        );
                    }
                    McpTransport::Command { .. } => {
                        server_rows.push(
                            row()
                                .w_full()
                                .gap(6.0)
                                .items_center()
                                .child(field_input(
                                    s,
                                    &format!("mcp:{}:command", server.id),
                                    "Command",
                                    false,
                                    t,
                                ))
                                .child(field_input(
                                    s,
                                    &format!("mcp:{}:args", server.id),
                                    "Arguments",
                                    false,
                                    t,
                                )),
                        );
                        server_rows.push(field_input(
                            s,
                            &format!("mcp:{}:env", server.id),
                            "Env: KEY=value;OTHER=value",
                            false,
                            t,
                        ));
                    }
                }
                server_rows.push(button(
                    format!("mcp-save-{}", server.id),
                    "Save server",
                    false,
                    t,
                    {
                        let id = server.id.clone();
                        move |s, _tx| s.ai_save_mcp_fields(&id)
                    },
                ));
                match &server.auth {
                    McpAuthConfig::Header { name, .. } => {
                        server_rows.push(status_line(
                            "Auth",
                            format!("Header · {name} (credential in vault)"),
                            t,
                        ));
                        server_rows.push(
                            row()
                                .w_full()
                                .gap(6.0)
                                .items_center()
                                .child(field_input(
                                    s,
                                    &format!("mcp:{}:secret", server.id),
                                    "Header value / token (stored in vault)",
                                    false,
                                    t,
                                ))
                                .child(button(
                                    format!("mcp-save-secret-{}", server.id),
                                    "Save credential",
                                    false,
                                    t,
                                    {
                                        let id = server.id.clone();
                                        move |s, _tx| s.ai_save_mcp_secret(&id)
                                    },
                                )),
                        );
                    }
                    McpAuthConfig::OAuth { redirect_port, .. } => {
                        server_rows.push(status_line(
                            "Auth",
                            format!("OAuth · loopback callback 127.0.0.1:{redirect_port}"),
                            t,
                        ));
                        server_rows.push(button(
                            format!("mcp-oauth-{}", server.id),
                            if s.ai.oauth_pending.as_deref() == Some(server.id.as_str()) {
                                "Waiting for browser…"
                            } else {
                                "Connect OAuth"
                            },
                            false,
                            t,
                            {
                                let id = server.id.clone();
                                move |s, _tx| s.ai_oauth_mcp_server(&id)
                            },
                        ));
                    }
                    McpAuthConfig::None => {
                        server_rows.push(status_line("Auth", "None", t));
                    }
                }
                let status =
                    s.ai.mcp_status
                        .get(&server.id)
                        .cloned()
                        .unwrap_or_else(|| "Stopped".to_owned());
                server_rows.push(status_line("Status", status, t));
                server_rows.push(
                    row()
                        .w_full()
                        .gap(6.0)
                        .flex_wrap()
                        .child(button(
                            format!("mcp-start-{}", server.id),
                            "Start",
                            false,
                            t,
                            {
                                let id = server.id.clone();
                                move |s, _tx| s.ai_start_mcp_server(&id)
                            },
                        ))
                        .child(button(
                            format!("mcp-test-{}", server.id),
                            "Test Connection",
                            false,
                            t,
                            {
                                let id = server.id.clone();
                                move |s, _tx| s.ai_test_mcp_server(&id)
                            },
                        ))
                        .child(button(
                            format!("mcp-stop-{}", server.id),
                            "Stop",
                            false,
                            t,
                            {
                                let id = server.id.clone();
                                move |s, _tx| s.ai_stop_mcp_server(&id)
                            },
                        ))
                        .child(button(
                            format!("mcp-delete-{}", server.id),
                            "Delete",
                            false,
                            t,
                            {
                                let id = server.id.clone();
                                move |s, _tx| s.ai_delete_mcp_server(&id)
                            },
                        )),
                );
            }
            mcp_cards.push(card(server_rows, t));
        }
        let mut add = vec![
            text("Add MCP server").font(sans(13.0, 600.0)).color(t.text),
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(field_input(s, "mcp:new:name", "Display name", false, t))
                .child(field_input(
                    s,
                    "mcp:new:handle",
                    "Handle (lowercase, e.g. docs)",
                    false,
                    t,
                )),
            action_row(
                "mcp-new-turn",
                "Transport",
                if s.ai_field_clone("mcp:new:turn") == "command" {
                    "Local command"
                } else {
                    "HTTP (remote/localhost)"
                },
                t,
                |s, _tx| {
                    let next = if s.ai_field_clone("mcp:new:turn") == "command" {
                        "http"
                    } else {
                        "command"
                    };
                    s.ai.set_field("mcp:new:turn", next);
                },
            ),
        ];
        if s.ai_field_clone("mcp:new:turn") == "command" {
            add.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .child(field_input(s, "mcp:new:command", "Command", false, t))
                    .child(field_input(s, "mcp:new:args", "Arguments", false, t)),
            );
            add.push(field_input(
                s,
                "mcp:new:env",
                "Env: KEY=value;OTHER=value",
                false,
                t,
            ));
        } else {
            add.push(field_input(
                s,
                "mcp:new:url",
                "https://… or http://127.0.0.1:…",
                false,
                t,
            ));
            add.push(
                text("Auth: leave empty for None; set a header secret below, or fill OAuth URLs for loopback OAuth.")
                    .font(mono(10.0, 450.0))
                    .color(t.faint)
                    .wrap(),
            );
            add.push(field_input(
                s,
                "mcp:new:oauth_auth",
                "OAuth authorize URL (optional)",
                false,
                t,
            ));
            add.push(field_input(
                s,
                "mcp:new:oauth_token",
                "OAuth token URL",
                false,
                t,
            ));
            add.push(field_input(
                s,
                "mcp:new:client_id",
                "OAuth client id",
                false,
                t,
            ));
            add.push(field_input(
                s,
                "mcp:new:secret",
                "Header credential (optional, stored in vault)",
                false,
                t,
            ));
        }
        add.push(button("mcp-add", "Add MCP server", true, t, |s, _tx| {
            s.ai_add_mcp_server()
        }));
        mcp_cards.push(card(add, t));
        for card_el in mcp_cards {
            pane = pane.child(card_el);
        }
    }
    pane
}

pub(crate) fn quick_actions_settings_view(s: &Launcher, t: &Theme) -> El {
    let qa = &s.ai.config.quick_actions;
    let mut pane = col().w_full().gap(12.0);
    pane = pane.child(section_title(
        "Quick Actions",
        "Transform the current selection with global shortcuts or launcher commands. Off by default; settings are stored sealed and excluded from backups.",
        t,
    ));
    let shared = qa
        .shared_model
        .as_ref()
        .and_then(|reference| s.ai.config.resolve_model(reference))
        .map(|(provider, model)| format!("{} · {}", provider.name, model.label))
        .unwrap_or_else(|| "Follow default".to_owned());
    pane = pane.child(card(
        vec![
            toggle_row(
                "qa-enable",
                "Enable Quick Actions",
                "Requires AI to be enabled. Captures the foreground selection only while a Quick Action runs.",
                qa.enabled,
                t,
                |s, _tx| s.ai_toggle_quick_actions(),
            ),
            action_row("qa-shared-model", "Shared model", shared, t, |s, _tx| s.ai_cycle_qa_shared_model()),
            action_row("qa-reasoning", "Reasoning effort", qa.reasoning_effort.label(), t, |s, _tx| s.ai_cycle_qa_reasoning()),
            action_row(
                "qa-translate-engine",
                "Translate engine",
                match qa.translate_engine {
                    TranslateEngine::Model => "Selected model",
                    TranslateEngine::LocalOllama => "Local Ollama (on-device)",
                },
                t,
                |s, _tx| s.ai_cycle_qa_translate_engine(),
            ),
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(col().w(140.0).child(text("Translate to").font(sans(12.0, 500.0)).color(t.muted_text)))
                .child(field_input(s, "qa.translate_target", "Target language", false, t))
                .child(button("qa-save-target", "Save", false, t, |s, _tx| {
                    s.ai.config.quick_actions.translate_target = s.ai_field_clone("qa.translate_target");
                    if s.ai_commit() {
                        s.ai.settings_notice = Some("Translate target saved".to_owned());
                    }
                })),
            text("Selection capture: Windows uses UI Automation with a Ctrl+C clipboard fallback; macOS uses Accessibility AXUIElement with a Cmd+C fallback; Linux uses the X11 PRIMARY selection with a clipboard fallback (Wayland is not supported for background capture). Translate uses the selected model or a local Ollama endpoint; no separate offline OS translation pack is assumed.")
                .font(mono(10.0, 450.0))
                .color(t.faint)
                .wrap(),
        ],
        t,
    ));
    if let Some(error) = &s.ai.settings_error {
        pane = pane.child(
            text(error.clone())
                .font(sans(11.5, 500.0))
                .color(t.danger)
                .wrap(),
        );
    }
    if qa.enabled {
        for error in &s.ai.qa_shortcut_errors {
            pane = pane.child(
                text(format!("Shortcut: {error}"))
                    .font(mono(10.5, 500.0))
                    .color(t.danger)
                    .wrap(),
            );
        }
    }
    for action in &qa.actions {
        let mut rows = vec![toggle_row(
            format!("qa-toggle-{}", action.id),
            action.name.clone(),
            format!(
                "{} · {} · {}",
                match action.output {
                    QuickActionOutput::Replace => "Replace selection",
                    QuickActionOutput::Preview => "Preview",
                    QuickActionOutput::Panel => "Panel",
                },
                match action.builtin {
                    Some(BuiltinAction::FixGrammar)
                    | Some(BuiltinAction::Rewrite)
                    | Some(BuiltinAction::Translate)
                    | Some(BuiltinAction::Summarize) => "built-in",
                    None => "custom",
                },
                action
                    .shortcut
                    .clone()
                    .unwrap_or_else(|| "no shortcut".to_owned())
            ),
            action.enabled,
            t,
            {
                let id = action.id.clone();
                move |s, _tx| s.ai_toggle_action(&id)
            },
        )];
        if action.enabled && qa.enabled {
            rows.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .child(field_input(
                        s,
                        &format!("qa:{}:name", action.id),
                        "Name",
                        false,
                        t,
                    ))
                    .child(field_input(
                        s,
                        &format!("qa:{}:icon", action.id),
                        "Icon",
                        false,
                        t,
                    ))
                    .child(field_input(
                        s,
                        &format!("qa:{}:shortcut", action.id),
                        &format!("Shortcut e.g. {}", platform_ui::example_shortcut()),
                        false,
                        t,
                    )),
            );
            rows.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_start()
                    .child(
                        col()
                            .w(120.0)
                            .pt(8.0)
                            .child(text("Prompt").font(sans(11.5, 500.0)).color(t.muted_text)),
                    )
                    .child(field_input(
                        s,
                        &format!("qa:{}:prompt", action.id),
                        "Prompt ({text} is replaced by the selection)",
                        true,
                        t,
                    )),
            );
            let model_label = action
                .model
                .as_ref()
                .and_then(|reference| s.ai.config.resolve_model(reference))
                .map(|(provider, model)| format!("{} · {}", provider.name, model.label))
                .unwrap_or_else(|| "Follow shared".to_owned());
            rows.push(
                row()
                    .w_full()
                    .gap(6.0)
                    .flex_wrap()
                    .items_center()
                    .child(button(
                        format!("qa-save-{}", action.id),
                        "Save action",
                        false,
                        t,
                        {
                            let id = action.id.clone();
                            move |s, _tx| s.ai_save_action_fields(&id)
                        },
                    ))
                    .child(button(
                        format!("qa-model-{}", action.id),
                        &format!("Model: {model_label}"),
                        false,
                        t,
                        {
                            let id = action.id.clone();
                            move |s, _tx| s.ai_cycle_action_model(&id)
                        },
                    ))
                    .child(button(
                        format!("qa-reason-{}", action.id),
                        &format!(
                            "Reasoning: {}",
                            action
                                .reasoning_effort
                                .map(|effort| effort.label().to_owned())
                                .unwrap_or_else(|| "Shared".to_owned())
                        ),
                        false,
                        t,
                        {
                            let id = action.id.clone();
                            move |s, _tx| s.ai_cycle_action_reasoning(&id)
                        },
                    ))
                    .child(if action.builtin.is_some() {
                        button(
                            format!("qa-restore-{}", action.id),
                            "Restore default prompt",
                            false,
                            t,
                            {
                                let id = action.id.clone();
                                move |s, _tx| s.ai_restore_action_prompt(&id)
                            },
                        )
                    } else {
                        button(format!("qa-delete-{}", action.id), "Delete", false, t, {
                            let id = action.id.clone();
                            move |s, _tx| s.ai_delete_action(&id)
                        })
                    }),
            );
        }
        pane = pane.child(card(rows, t));
    }
    let add = vec![
        text("Add custom action")
            .font(sans(13.0, 600.0))
            .color(t.text),
        row()
            .w_full()
            .gap(6.0)
            .items_center()
            .child(field_input(s, "qa:new:name", "Action name", false, t))
            .child(field_input(s, "qa:new:icon", "Icon", false, t)),
        field_input(
            s,
            "qa:new:prompt",
            "Prompt — use {text} for the selection",
            true,
            t,
        ),
        row().w_full().justify_end().child(button(
            "qa-add-custom",
            "Add action",
            true,
            t,
            |s, _tx| {
                s.ai_add_custom_action();
            },
        )),
        text("Custom actions run in Preview mode (Copy / Replace from the panel).")
            .font(mono(10.0, 450.0))
            .color(t.faint)
            .wrap(),
    ];
    pane = pane.child(card(add, t));
    pane
}
