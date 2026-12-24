//! Raycast-style rendering for the Extensions detail surface.
//!
//! Full-width single-line rows with inline metadata, section counts, a
//! right-aligned command footer (primary action + Actions), a header filter
//! menu, and Homebrew's key/value detail pane.

use ansa_extensions::{ExtensionAction, ExtensionResult, InstalledExtension};
use rune::{Color, Cursor, El, ScrollSpec, TextStyle, Tx, col, el, icon, row, text};

use crate::Launcher;
use crate::extensions::{ExtensionMode, ExtensionView};
use crate::features::FeatureMode;
use crate::icons::Icon;
use crate::platform_ui;
use crate::theme::{CARD_RADIUS, CHIP_RADIUS, CLEAR, FLOATING_FOOTER_INSET, ROW_RADIUS, Theme};

fn sans(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn mono(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).mono()
}

fn selection_fill(t: Theme, glass: bool, selected: bool) -> Color {
    if selected { t.selected(glass) } else { CLEAR }
}

fn keycap(label: &str, t: Theme) -> El {
    row()
        .h(22.0)
        .min_w(22.0)
        .px(6.0)
        .center()
        .radius(6.0)
        .fill(t.surface_raised.alpha(0.5))
        .border(1.0, t.border)
        .child(
            text(label.to_owned())
                .font(mono(10.5, 500.0))
                .color(t.muted_text),
        )
}

fn glyph_tile(glyph: Icon, size: f32, t: Theme, selected: bool) -> El {
    el().size(size, size)
        .center()
        .radius(8.0)
        .fill(if selected { t.selected(false) } else { t.tile })
        .child(icon(glyph.rune(), size * 0.52).color(t.text))
}

fn extension_glyph(extension: &InstalledExtension) -> Icon {
    match extension.icon.as_deref() {
        Some("palette" | "color" | "theme") => Icon::Theme,
        Some("play" | "music" | "spotify") => Icon::Play,
        Some("code" | "github") => Icon::Code,
        Some("terminal" | "brew") => Icon::Terminal,
        Some("link" | "web") => Icon::Link,
        Some("copy") => Icon::Copy,
        Some("doc") => Icon::Doc,
        Some("search") => Icon::Search,
        Some("info") => Icon::Info,
        _ => Icon::Layers,
    }
}

fn action_glyph(action: &ExtensionAction) -> Icon {
    match action {
        ExtensionAction::OpenUrl { .. } => Icon::Link,
        ExtensionAction::OpenUri { .. } => Icon::Play,
        ExtensionAction::Copy { .. } => Icon::Copy,
        ExtensionAction::Run { .. } => Icon::Terminal,
        ExtensionAction::Remote { .. } => Icon::Search,
        ExtensionAction::SaveColor { .. } => Icon::Pin,
        ExtensionAction::Media { .. } => Icon::Play,
        ExtensionAction::SpotifyLogin => Icon::Open,
        ExtensionAction::SpotifyLogout => Icon::Back,
    }
}

fn section_label(label: &str, t: &Theme) -> El {
    text(label.to_owned())
        .font(mono(10.0, 500.0))
        .color(t.faint)
}

fn empty_detail(glyph: Icon, title: &str, body: &str, t: &Theme) -> El {
    col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(8.0)
        .padding(24.0)
        .child(
            el().size(48.0, 48.0)
                .center()
                .radius(14.0)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(icon(glyph.rune(), 24.0).color(t.faint)),
        )
        .child(
            text(title.to_owned())
                .font(sans(15.0, 600.0))
                .color(t.text)
                .align(rune::Align::Center),
        )
        .child(
            text(body.to_owned())
                .font(sans(12.0, 450.0).lh(18.0))
                .color(t.muted_text)
                .wrap()
                .align(rune::Align::Center)
                .max_w(430.0),
        )
}

fn split_layout(list: El, right: El, t: &Theme) -> El {
    row()
        .key("split")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            el().key("list-pane")
                .w_full()
                .h_full()
                .min_h(0.0)
                .grow(6.0)
                .shrink()
                .child(list),
        )
        .child(el().key("split-divider").w(1.0).h_full().linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, t.border.alpha(0.0)),
                (0.14, t.border),
                (0.86, t.border),
                (1.0, t.border.alpha(0.0)),
            ],
        ))
        .child(
            el().key("preview-pane")
                .h_full()
                .min_h(0.0)
                .grow(5.0)
                .shrink()
                .child(right),
        )
}

fn list_shell(children: Vec<El>) -> El {
    let mut list = col()
        .key("list")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(8.0)
        .pt(6.0)
        .pb(FLOATING_FOOTER_INSET + 44.0)
        .gap(1.0);
    for child in children {
        list = list.child(child);
    }
    list
}

/// Left footer pill content for the Extensions surface: extension glyph and
/// name (or "Extensions" in the manager).
pub(crate) fn search_pill(s: &Launcher) -> (Icon, String) {
    match s.local.mode.as_ref() {
        Some(FeatureMode::Extensions(mode)) => match &mode.view {
            ExtensionView::Manager if mode.store.is_some() => (Icon::Layers, "Store".to_owned()),
            ExtensionView::Manager => (Icon::Layers, "Extensions".to_owned()),
            ExtensionView::Detail { id } => s
                .extensions
                .extension(id)
                .map(|extension| (extension_glyph(extension), extension.name.clone()))
                .unwrap_or((Icon::Layers, "Extensions".to_owned())),
        },
        _ => (Icon::Layers, "Extensions".to_owned()),
    }
}

fn accessory_label(badge: &str) -> String {
    match badge {
        "repo" => "Repository".to_owned(),
        "pr" => "Pull Request".to_owned(),
        "issue" => "Issue".to_owned(),
        "user" => "User".to_owned(),
        "code" => "Code".to_owned(),
        "fetch" => "Fetch".to_owned(),
        "open" => "Open".to_owned(),
        "app" => "App".to_owned(),
        "web" => "Web".to_owned(),
        "copy" => "Copy".to_owned(),
        "run" => "Run".to_owned(),
        "search" => "Search".to_owned(),
        "media" => "Media".to_owned(),
        "load" => "Load".to_owned(),
        "upgrade" => "Upgrade".to_owned(),
        "saved" => "Saved".to_owned(),
        "preset" => "Preset".to_owned(),
        "login" => "Login".to_owned(),
        "logout" => "Logout".to_owned(),
        "account" => "Account".to_owned(),
        "track" => "Track".to_owned(),
        "album" => "Album".to_owned(),
        "artist" => "Artist".to_owned(),
        "playlist" => "Playlist".to_owned(),
        "formula" => "Formula".to_owned(),
        "cask" => "Cask".to_owned(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

fn primary_label(extension_id: &str, result_id: &str, action: &ExtensionAction) -> String {
    match action {
        ExtensionAction::Copy { .. } => "Copy to Clipboard".to_owned(),
        ExtensionAction::OpenUrl { .. } => {
            if extension_id == "github" {
                "Open in Browser".to_owned()
            } else if extension_id == "brew" {
                "Open Page".to_owned()
            } else if result_id == "spotify-account" {
                "Open Account".to_owned()
            } else {
                "Open Link".to_owned()
            }
        }
        ExtensionAction::OpenUri { .. } => "Open in Spotify".to_owned(),
        ExtensionAction::Run { args, .. } => {
            if args.first().map(String::as_str) == Some("info") {
                "Show Details".to_owned()
            } else {
                "Run Command".to_owned()
            }
        }
        ExtensionAction::Remote { .. } => {
            if extension_id == "github" {
                "Fetch from GitHub".to_owned()
            } else {
                "Search Spotify".to_owned()
            }
        }
        ExtensionAction::SaveColor { .. } => "Save Color".to_owned(),
        ExtensionAction::Media { command } => command.label().to_owned(),
        ExtensionAction::SpotifyLogin => "Log in with Spotify".to_owned(),
        ExtensionAction::SpotifyLogout => "Log out".to_owned(),
    }
}

fn footer_primary(s: &Launcher) -> Option<String> {
    let Some(FeatureMode::Extensions(mode)) = s.local.mode.as_ref() else {
        return None;
    };
    if mode.is_running() {
        return Some("Cancel Run".to_owned());
    }
    if mode.active_remote.is_some() || mode.login_pending {
        return None;
    }
    if let Some(store) = &mode.store {
        if store.loading || store.pending_install.is_some() {
            return None;
        }
        let entry = store.entries.get(store.selected)?;
        return Some(if s.extensions.extension(&entry.id).is_some() {
            "Open Extension".to_owned()
        } else {
            "Install".to_owned()
        });
    }
    match &mode.view {
        ExtensionView::Manager if mode.selected == 0 => Some("Browse Extensions".to_owned()),
        ExtensionView::Manager => s.selected_manager_extension().map(|extension| {
            if extension.enabled {
                "Open Extension".to_owned()
            } else {
                "Enable Extension".to_owned()
            }
        }),
        ExtensionView::Detail { id } => {
            let result = mode.selected_result()?;
            Some(primary_label(id, &result.id, &result.action))
        }
    }
}

/// Right-aligned Raycast-style command footer: primary action pill followed by
/// the Actions pill.
pub(crate) fn floating_footer(s: &Launcher, t: &Theme) -> El {
    let panel_open = s.panel.is_some();
    let fill = if panel_open {
        t.surface_raised.alpha(if s.glass { 0.80 } else { 1.0 })
    } else {
        t.surface.alpha(if s.glass { 0.74 } else { 1.0 })
    };
    let sheen_top = if t.dark {
        Color::WHITE.alpha(if panel_open { 0.09 } else { 0.06 })
    } else {
        Color::WHITE.alpha(0.45)
    };
    let border = if panel_open {
        t.border_strong
    } else {
        t.border
    };
    let shadow = rune::Shadow {
        x: 0.0,
        y: 4.0,
        blur: 16.0,
        spread: -2.0,
        color: Color::BLACK.alpha(0.32),
        inset: false,
    };
    let mut right = row()
        .key("footer-extension-actions")
        .pin(
            None,
            None,
            Some(FLOATING_FOOTER_INSET),
            Some(FLOATING_FOOTER_INSET),
        )
        .gap(8.0)
        .items_center();
    if let Some(primary) = footer_primary(s) {
        right = right.child(
            row()
                .key("footer-primary-action")
                .role("button")
                .label(primary.clone())
                .focusable(true)
                .hit()
                .h(32.0)
                .px(12.0)
                .gap(7.0)
                .center()
                .radius(16.0)
                .fill(fill)
                .gradient(sheen_top, Color::WHITE.alpha(0.0))
                .border(1.0, border)
                .box_shadow(shadow)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, tx: &mut Tx| s.activate_extension(tx))
                .child(text(primary).font(sans(12.0, 500.0).lh(18.0)).color(t.text))
                .child(keycap(platform_ui::enter_key(), *t)),
        );
    }
    right.child(
        row()
            .key("footer-actions")
            .role("button")
            .label("Actions")
            .focusable(true)
            .hit()
            .h(32.0)
            .px(12.0)
            .gap(7.0)
            .center()
            .radius(16.0)
            .fill(fill)
            .gradient(sheen_top, Color::WHITE.alpha(0.0))
            .border(1.0, border)
            .box_shadow(shadow)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut Launcher, tx: &mut Tx| crate::input::toggle_actions(s, tx))
            .child(
                text("Actions")
                    .font(sans(12.0, 500.0).lh(18.0))
                    .color(t.text),
            )
            .child(
                row()
                    .gap(4.0)
                    .items_center()
                    .child(keycap(platform_ui::action_keycaps()[0], *t))
                    .child(keycap(platform_ui::action_keycaps()[1], *t)),
            ),
    )
}

/// Section filter dropdown menu anchored under the header filter control.
pub(crate) fn filter_menu(s: &Launcher, mode: &ExtensionMode, t: &Theme) -> El {
    let current = mode.section_filter.clone();
    let mut options: Vec<Option<String>> = vec![None];
    options.extend(s.extension_section_options().into_iter().map(Some));
    let mut items = col().w_full().gap(2.0);
    for option in options {
        let selected = option == current;
        let label = option.clone().unwrap_or_else(|| "All".to_owned());
        items = items.child(
            row()
                .key(format!("extension-filter-{}", label))
                .role("button")
                .label(label.clone())
                .focusable(true)
                .hit()
                .w_full()
                .h(30.0)
                .px(9.0)
                .gap(8.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(if selected { t.selected(s.glass) } else { CLEAR })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, _tx: &mut Tx| {
                    s.set_extension_section_filter(option.clone());
                })
                .child(
                    text(label)
                        .font(sans(12.5, if selected { 600.0 } else { 500.0 }))
                        .color(if selected { t.text } else { t.muted_text })
                        .grow(1.0),
                )
                .child(
                    icon(Icon::Right.rune(), 12.0)
                        .color(t.text)
                        .opacity(if selected { 1.0 } else { 0.0 }),
                ),
        );
    }
    el().key("extension-filter-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .hit()
        .on_press(|s: &mut Launcher, _tx: &mut Tx| s.close_extension_filter())
        .child(
            col()
                .key("extension-filter-menu")
                .pin(None, Some(48.0), Some(54.0), None)
                .w(210.0)
                .padding(5.0)
                .gap(2.0)
                .radius(CARD_RADIUS)
                .continuous_corners()
                .fill(t.surface)
                .border(1.0, t.border_strong)
                .box_shadow(rune::Shadow {
                    x: 0.0,
                    y: 10.0,
                    blur: 28.0,
                    spread: -4.0,
                    color: Color::BLACK.alpha(0.38),
                    inset: false,
                })
                .on_press(|_: &mut Launcher, _: &mut Tx| {})
                .child(items),
        )
}

fn console_preview(mode: &ExtensionMode, t: &Theme) -> El {
    let mut console = col().w_full().gap(2.0);
    for line in &mode.console {
        let color = match line.kind {
            crate::extensions::ExtensionConsoleKind::Stdout => t.text,
            crate::extensions::ExtensionConsoleKind::Stderr
            | crate::extensions::ExtensionConsoleKind::Error => t.danger,
            crate::extensions::ExtensionConsoleKind::Info => t.muted_text,
        };
        console = console.child(
            text(line.text.clone())
                .font(mono(11.5, 450.0).lh(18.0))
                .color(color)
                .wrap(),
        );
    }
    col()
        .key("extension-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(18.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    text(if mode.is_running() {
                        "Command output · running"
                    } else {
                        "Command output"
                    })
                    .font(mono(10.5, 500.0))
                    .color(t.muted_text)
                    .grow(1.0),
                )
                .child(if mode.is_running() {
                    keycap("Esc cancels", *t)
                } else {
                    el()
                }),
        )
        .child(
            col()
                .key("extension-console")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: true })
                .padding(14.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(console),
        )
}

fn brew_field_row(label: &str, value: &str, t: &Theme) -> El {
    row()
        .w_full()
        .min_h(32.0)
        .px(12.0)
        .py(5.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(t.surface_raised.alpha(if t.dark { 0.55 } else { 0.5 }))
        .child(
            text(label.to_owned())
                .font(sans(11.5, 450.0))
                .color(t.muted_text)
                .w(126.0),
        )
        .child(
            text(value.to_owned())
                .font(sans(12.0, 550.0))
                .color(t.text)
                .truncate()
                .grow(1.0),
        )
}

fn brew_preview(
    extension: Option<&InstalledExtension>,
    result: &ExtensionResult,
    mode: &ExtensionMode,
    t: &Theme,
) -> El {
    let status = result
        .subtitle
        .split(" · Homebrew")
        .next()
        .unwrap_or(&result.subtitle)
        .to_owned();
    let fields = col()
        .w_full()
        .gap(2.0)
        .child(brew_field_row("Package", &result.title, t))
        .child(brew_field_row("Type", &accessory_label(&result.badge), t))
        .child(brew_field_row("Version / status", &status, t))
        .child(brew_field_row("Command", &result.target, t));
    let notes: Vec<&str> = result
        .detail
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.contains(':'))
        .collect();
    let mut pane = col()
        .key("extension-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(18.0)
        .gap(12.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(glyph_tile(action_glyph(&result.action), 40.0, *t, false))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(result.title.clone())
                                .font(sans(17.0, 650.0))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(format!(
                                "{} · {}",
                                extension.map(|e| e.name.as_str()).unwrap_or("Homebrew"),
                                accessory_label(&result.badge)
                            ))
                            .font(mono(10.5, 450.0))
                            .color(t.muted_text),
                        ),
                ),
        )
        .child(
            col()
                .w_full()
                .padding(6.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(fields),
        );
    if !notes.is_empty() {
        let mut note_col = col().w_full().gap(4.0);
        for note in notes {
            note_col = note_col.child(
                text(note.to_owned())
                    .font(sans(12.0, 450.0).lh(18.0))
                    .color(t.muted_text)
                    .wrap(),
            );
        }
        pane = pane.child(
            col()
                .w_full()
                .padding(12.0)
                .gap(4.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(section_label("Notes", t))
                .child(note_col),
        );
    }
    if !result.secondary_actions.is_empty() {
        let labels = result
            .secondary_actions
            .iter()
            .map(|secondary| secondary.label.clone())
            .collect::<Vec<_>>()
            .join(" · ");
        pane = pane.child(
            col()
                .w_full()
                .gap(4.0)
                .child(section_label("More actions", t))
                .child(
                    text(labels)
                        .font(mono(10.5, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        );
    }
    if let Some(notice) = &mode.notice {
        pane = pane.child(
            text(notice.clone())
                .font(sans(11.5, 450.0))
                .color(t.muted_text)
                .wrap(),
        );
    }
    pane
}

/// Detail surface for a single extension. GitHub, Color Picker and Spotify use
/// a full-width Raycast-style list; Homebrew keeps the split list + detail
/// card layout.
pub(crate) fn detail_surface(s: &Launcher, mode: &ExtensionMode, t: &Theme) -> El {
    let extension_id = mode.extension_id();
    let extension = extension_id.and_then(|id| s.extensions.extension(id));
    let title = extension
        .map(|extension| extension.name.clone())
        .unwrap_or_else(|| "Extension".to_owned());
    let is_brew = extension_id == Some("brew");
    let mut rows = Vec::new();
    if mode.login_pending && !mode.results.is_empty() {
        rows.push(
            row()
                .w_full()
                .h(30.0)
                .px(12.0)
                .gap(8.0)
                .items_center()
                .child(icon(Icon::Search.rune(), 14.0).color(t.muted_text))
                .child(
                    text("Waiting for Spotify login in your browser…".to_owned())
                        .font(sans(11.5, 500.0))
                        .color(t.muted_text)
                        .truncate(),
                ),
        );
    }
    if let Some(active) = &mode.active_remote
        && !mode.results.is_empty()
    {
        rows.push(
            row()
                .w_full()
                .h(30.0)
                .px(12.0)
                .gap(8.0)
                .items_center()
                .child(icon(Icon::Search.rune(), 14.0).color(t.muted_text))
                .child(
                    text(format!("Loading {}…", active.label))
                        .font(sans(11.5, 500.0))
                        .color(t.muted_text)
                        .truncate(),
                ),
        );
    }
    if let Some(notice) = &mode.notice
        && !mode.results.is_empty()
        && mode.active_remote.is_none()
        && !mode.login_pending
        && !is_brew
    {
        rows.push(
            el().w_full().min_w(0.0).px(12.0).pt(6.0).pb(2.0).child(
                text(notice.clone())
                    .w_full()
                    .font(sans(11.5, 450.0))
                    .color(t.muted_text)
                    .wrap(),
            ),
        );
    }
    let mut section_counts: Vec<(String, usize)> = Vec::new();
    for result in &mode.all_results {
        if let Some(section) = &result.section {
            if let Some(entry) = section_counts.iter_mut().find(|(name, _)| name == section) {
                entry.1 += 1;
            } else {
                section_counts.push((section.clone(), 1));
            }
        }
    }
    let mut last_section: Option<&str> = None;
    for (index, result) in mode.results.iter().enumerate() {
        if let Some(section) = result.section.as_deref()
            && last_section != Some(section)
        {
            let count = section_counts
                .iter()
                .find(|(name, _)| name == section)
                .map(|(_, count)| *count)
                .unwrap_or(0);
            rows.push(
                row()
                    .w_full()
                    .h(28.0)
                    .px(12.0)
                    .gap(8.0)
                    .items_center()
                    .child(
                        text(section.to_owned())
                            .font(sans(11.5, 500.0))
                            .color(t.muted_text),
                    )
                    .child(
                        text(count.to_string())
                            .font(sans(11.5, 450.0))
                            .color(t.faint),
                    ),
            );
            last_section = Some(section);
        }
        let selected = mode.selected == index;
        let leading = match result.swatch {
            Some([red, green, blue]) => el().w(24.0).center().child(
                el().size(20.0, 20.0)
                    .radius(10.0)
                    .fill(Color::srgb_u8(red, green, blue))
                    .border(1.0, t.border),
            ),
            None => el().w(24.0).center().child(
                icon(action_glyph(&result.action).rune(), 17.0).color(if selected {
                    t.text
                } else {
                    t.muted_text
                }),
            ),
        };
        let mut title_row = row().gap(8.0).items_center().grow(1.0).min_w(0.0);
        if result.badge == "Saved" {
            title_row = title_row.child(text("✓".to_owned()).font(sans(12.5, 600.0)).color(t.text));
        }
        title_row = title_row
            .child(
                text(result.title.clone())
                    .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                    .color(t.text)
                    .truncate()
                    .max_w(430.0),
            )
            .child(
                text(result.subtitle.clone())
                    .font(sans(12.0, 450.0))
                    .color(t.faint)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            );
        rows.push(
            row()
                .key(format!("extension-result-{index}"))
                .role("button")
                .label(result.title.clone())
                .focusable(true)
                .hit()
                .w_full()
                .h(44.0)
                .px(12.0)
                .gap(10.0)
                .items_center()
                .radius(ROW_RADIUS)
                .fill(selection_fill(*t, s.glass, selected))
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                    s.select_feature_row(index);
                    tx.focus("feature-search", false);
                    s.activate_extension(tx);
                })
                .child(leading)
                .child(title_row)
                .child(
                    text(accessory_label(&result.badge))
                        .font(sans(11.5, 450.0))
                        .color(t.muted_text)
                        .truncate()
                        .max_w(180.0),
                ),
        );
    }
    if mode.results.is_empty() && mode.is_running() {
        let label = mode
            .active_run
            .as_ref()
            .map(|run| run.label.clone())
            .unwrap_or_else(|| "the command".to_owned());
        rows.push(empty_detail(
            Icon::Terminal,
            "Running…",
            &format!("Waiting for {label} to finish. Esc cancels."),
            t,
        ));
    }
    if mode.results.is_empty() && !mode.is_running() {
        let (glyph, heading, body) = if let Some(active) = &mode.active_remote {
            (
                Icon::Search,
                "Loading…".to_owned(),
                format!("Fetching {}…", active.label),
            )
        } else if mode.login_pending {
            (
                Icon::Open,
                "Waiting for Spotify login…".to_owned(),
                "Finish signing in in your browser. Esc returns to search.".to_owned(),
            )
        } else {
            (
                Icon::Search,
                title.clone(),
                mode.notice
                    .clone()
                    .unwrap_or_else(|| "Type a query above to use this extension.".to_owned()),
            )
        };
        rows.push(empty_detail(glyph, &heading, &body, t));
    }
    if is_brew {
        let show_console = mode.is_running() || !mode.console.is_empty();
        let pane = if show_console {
            console_preview(mode, t)
        } else if let Some(result) = mode.selected_result() {
            brew_preview(extension, result, mode, t)
        } else {
            col()
                .w_full()
                .h_full()
                .center()
                .gap(6.0)
                .padding(24.0)
                .child(text(title).font(sans(15.0, 600.0)).color(t.text))
                .child(
                    text(
                        mode.notice
                            .clone()
                            .unwrap_or_else(|| "Type above to run this extension.".to_owned()),
                    )
                    .font(sans(12.0, 450.0))
                    .color(t.muted_text)
                    .wrap(),
                )
        };
        split_layout(list_shell(rows), pane, t)
    } else {
        list_shell(rows)
    }
}
