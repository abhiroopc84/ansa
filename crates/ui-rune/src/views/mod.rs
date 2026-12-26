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

use rune::{Color, El, icon};

use crate::icons::Icon;

/// Whole-point mark size for an icon centred in a fixed square tile or button.
///
/// Matching the container's parity leaves a whole-point inset on each side.
/// On a tie the larger candidate wins so dense marks remain legible.
fn centered_icon_size(box_size: f32, desired_size: f32) -> f32 {
    let box_parity = box_size.round().max(1.0) as i32 & 1;
    let target = desired_size.max(1.0);
    let mut px = target.round().max(1.0) as i32;
    if (px & 1) != box_parity {
        let down = (px - 1).max(1);
        let up = px + 1;
        let down_ok = (down & 1) == box_parity;
        let use_down = down_ok && target - (down as f32) < (up as f32) - target;
        px = if use_down { down } else { up };
    }
    px as f32
}

/// A glyph centred along a fixed-size axis of a rounded tile, button or chip.
///
/// Rune snaps a resting monochrome glyph's origin to whole device pixels, which biases
/// a centred mark by half a pixel whenever its side or inset is not a whole device
/// pixel. Keep snapping while the resting geometry already lands on that grid (sharp
/// 1x paint and retained-scroll eligible); opt only this icon leaf out when snapping
/// would pull it off the container's centre. The surrounding background keeps its own
/// snapping.
pub(crate) fn centered_icon(
    glyph: Icon,
    box_size: f32,
    desired_size: f32,
    color: Color,
    scale: f32,
) -> El {
    centered_glyph(glyph.rune(), box_size, desired_size, color, scale)
}

/// Same centring and snapping rules as [`centered_icon`] for a resolved Rune
/// glyph, including filled and two-tone icon variants.
pub(crate) fn centered_glyph(
    glyph: &'static rune::Icon,
    box_size: f32,
    desired_size: f32,
    color: Color,
    scale: f32,
) -> El {
    let glyph_size = centered_icon_size(box_size, desired_size);
    let side = glyph_size * scale;
    let inset = (box_size - glyph_size) * 0.5 * scale;
    let aligned = (side - side.round()).abs() < 1e-4 && (inset - inset.round()).abs() < 1e-4;
    icon(glyph, glyph_size).color(color).pixel_snap(aligned)
}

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
