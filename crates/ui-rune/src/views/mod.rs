//! Feature surface models and render modules.

pub(crate) mod agents;
pub(crate) mod ai;
pub(crate) mod ai_settings;
pub(crate) mod camera;
pub(crate) mod clipboard;
pub(crate) mod extension_ui;
pub(crate) mod files;
pub(crate) mod launcher;
pub(crate) mod mcp;
pub(crate) mod scripts;
pub(crate) mod settings;
pub(crate) mod snippets;
pub(crate) mod windows;

/// Static metadata for a feature surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FeatureView {
    pub(crate) id: &'static str,
    pub(crate) title: &'static str,
    pub(crate) record_kind: Option<&'static str>,
    pub(crate) state: &'static str,
    pub(crate) owner: &'static str,
}

pub(crate) const FEATURE_VIEWS: &[FeatureView] = &[
    clipboard::VIEW,
    snippets::VIEW,
    scripts::VIEW,
    agents::VIEW,
    mcp::VIEW,
    windows::VIEW,
    files::VIEW,
];

pub(crate) fn scaffold_status() -> String {
    format!(
        "Local features: clipboard history, snippets, scripts and window actions are wired into search and keyboard modes. Clipboard history is sealed through the vault; snippets and scripts persist through revisioned generic records. Agents, MCP and file search remain scaffolds ({} of {} views with a generic record namespace).",
        FEATURE_VIEWS
            .iter()
            .filter(|view| view.record_kind.is_some())
            .count(),
        FEATURE_VIEWS.len()
    )
}
