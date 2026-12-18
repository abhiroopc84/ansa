//! Cross-platform GPUI drop shadow for the launcher panel.
//!
//! GPUI 0.3 ships `BoxShadow` and paints it with a blurred rounded-rectangle
//! SDF (`Window::paint_drop_shadows`). That primitive is sufficient for blur,
//! offset, spread and rounded corners, but a plain `.shadow(..)` on the panel
//! also fills the area behind the element. For the translucent glass panel
//! that would tint the acrylic inside the panel, changing the panel itself
//! instead of only casting a shadow outside it. The launcher therefore paints
//! the same native GPUI `BoxShadow` primitive clipped to the complement of
//! the rounded panel silhouette: the shadow is fully visible in the gutter
//! and never contributes pixels under the panel.

use gpui::{
    Bounds, BoxShadow, ContentMask, Corners, Div, Pixels, Window, canvas, div, point, prelude::*,
    px,
};

use crate::visual::CORNER_RADIUS;

/// Transparent gutter around the launcher panel reserved for the drop shadow.
///
/// The Windows native window layer uses the same logical value when sizing
/// the HWND, positioning its glass companion and hit-testing the gutter.
#[cfg(target_os = "windows")]
pub(crate) const SHADOW_INSET: f32 = ansa_platform_windows::LAUNCHER_SHADOW_INSET;
#[cfg(not(target_os = "windows"))]
pub(crate) const SHADOW_INSET: f32 = 20.;

const SHADOW_OFFSET_Y: f32 = 3.;
const SHADOW_BLUR_RADIUS: f32 = 5.5;
const SHADOW_ALPHA: f32 = 0.36;

pub(crate) fn launcher_shadows() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(
            px(0.),
            px(SHADOW_OFFSET_Y),
            gpui::black().opacity(SHADOW_ALPHA),
        )
        .blur_radius(px(SHADOW_BLUR_RADIUS)),
    ]
}

/// Logical outer window extent including the transparent shadow gutter.
pub(crate) fn with_gutter(panel_extent: f32) -> f32 {
    panel_extent + 2. * SHADOW_INSET
}

/// Logical width available to the panel inside the launcher window.
pub(crate) fn panel_width(window: &Window, show_shadow: bool) -> Pixels {
    let inset = if show_shadow { SHADOW_INSET } else { 0. };
    window.viewport_size().width - px(2. * inset)
}

/// Places `panel` inside a transparent gutter and casts its GPUI shadow.
/// When `show_shadow` is false the panel fills the window and the window bounds
/// match the visible rounded panel exactly.
pub(crate) fn with_launcher_shadow(panel: Div, show_shadow: bool) -> Div {
    if !show_shadow || SHADOW_INSET <= 0. {
        return div().size_full().relative().child(panel);
    }
    div()
        .size_full()
        .relative()
        .p(px(SHADOW_INSET))
        .child(
            canvas(
                |_, _, _| (),
                |bounds, (), window, _cx| paint_launcher_shadow(bounds, window),
            )
            .absolute()
            .inset_0(),
        )
        .child(panel)
}

fn paint_launcher_shadow(bounds: Bounds<Pixels>, window: &mut Window) {
    let panel = bounds.dilate(-px(SHADOW_INSET));
    if panel.is_empty() {
        return;
    }
    let shadows = launcher_shadows();
    let corner_radii = Corners::all(px(CORNER_RADIUS));
    let scale = window.scale_factor();
    for rect in shadow_clip_rects(bounds, panel, scale) {
        let content_mask = ContentMask {
            bounds: device_rect_bounds(rect, scale),
        };
        window.with_content_mask(Some(content_mask), |window| {
            window.paint_drop_shadows(panel, corner_radii, &shadows);
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DeviceRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl DeviceRect {
    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }
}

/// Partition the area outside the rounded panel silhouette into disjoint
/// device-pixel rectangles. Clipping to a partition lets the native GPUI
/// blurred-rounded-rect shadow draw only outside the panel; the tiny inward
/// nudge keeps adjacent masks on the exact same device boundary so no pixel
/// receives the translucent shadow twice.
fn shadow_clip_rects(window: Bounds<Pixels>, panel: Bounds<Pixels>, scale: f32) -> Vec<DeviceRect> {
    let scale = scale.max(f32::EPSILON);
    let win_l = (window.left().as_f32() * scale).floor() as i32;
    let win_t = (window.top().as_f32() * scale).floor() as i32;
    let win_r = (window.right().as_f32() * scale).ceil() as i32;
    let win_b = (window.bottom().as_f32() * scale).ceil() as i32;

    let pl = (panel.left().as_f32() * scale).floor() as i32;
    let pt = (panel.top().as_f32() * scale).floor() as i32;
    let pr = (panel.right().as_f32() * scale).ceil() as i32;
    let pb = (panel.bottom().as_f32() * scale).ceil() as i32;

    let mut rects = Vec::new();
    let mut push = |left: i32, top: i32, right: i32, bottom: i32| {
        let rect = DeviceRect {
            left,
            top,
            right,
            bottom,
        };
        if !rect.is_empty() {
            rects.push(rect);
        }
    };

    // Four rectangles around the panel's bounding box.
    push(win_l, win_t, win_r, pt);
    push(win_l, pb, win_r, win_b);
    push(win_l, pt, pl, pb);
    push(pr, pt, win_r, pb);

    // The four corner cutouts inside the panel's bounding box. These are the
    // only parts outside the silhouette that the four strips above miss.
    let panel_w = (pr - pl).max(0) as f32;
    let panel_h = (pb - pt).max(0) as f32;
    let radius = (CORNER_RADIUS * scale)
        .min(panel_w / 2.)
        .min(panel_h / 2.)
        .max(0.);
    if radius > 0. {
        let span = radius.ceil() as i32;
        let r = radius as f64;
        push_corner_cutout(&mut rects, pl, pt, span, pl as f64 + r, pt as f64 + r, r);
        push_corner_cutout(
            &mut rects,
            pr - span,
            pt,
            span,
            pr as f64 - r,
            pt as f64 + r,
            r,
        );
        push_corner_cutout(
            &mut rects,
            pl,
            pb - span,
            span,
            pl as f64 + r,
            pb as f64 - r,
            r,
        );
        push_corner_cutout(
            &mut rects,
            pr - span,
            pb - span,
            span,
            pr as f64 - r,
            pb as f64 - r,
            r,
        );
    }

    rects
}

/// Emit rectangles covering pixels whose centers lie outside the corner arc
/// within one corner square. Runs of outside pixels in adjacent columns are
/// merged when their vertical extent matches.
fn push_corner_cutout(
    rects: &mut Vec<DeviceRect>,
    x_base: i32,
    y_base: i32,
    span: i32,
    circle_x: f64,
    circle_y: f64,
    radius: f64,
) {
    if span <= 0 {
        return;
    }
    let radius_squared = radius * radius;
    for col in 0..span {
        let x = x_base + col;
        let center_x = x as f64 + 0.5;
        let dx = center_x - circle_x;
        let mut row = 0;
        while row < span {
            let center_y = (y_base + row) as f64 + 0.5;
            let dy = center_y - circle_y;
            if dx * dx + dy * dy <= radius_squared {
                row += 1;
                continue;
            }
            let start = row;
            row += 1;
            while row < span {
                let center_y = (y_base + row) as f64 + 0.5;
                let dy = center_y - circle_y;
                if dx * dx + dy * dy > radius_squared {
                    row += 1;
                } else {
                    break;
                }
            }
            let rect = DeviceRect {
                left: x,
                top: y_base + start,
                right: x + 1,
                bottom: y_base + row,
            };
            if let Some(last) = rects.last_mut()
                && last.right == rect.left
                && last.top == rect.top
                && last.bottom == rect.bottom
            {
                last.right = rect.right;
            } else {
                rects.push(rect);
            }
        }
    }
}

fn device_rect_bounds(rect: DeviceRect, scale: f32) -> Bounds<Pixels> {
    // cover_bounds() floors the left/top and ceils the right/bottom after
    // scaling. Nudging inward by a small logical amount pins every mask to the
    // exact device-pixel rectangle computed by the partition.
    let nudge = 0.001_f32;
    let left = (rect.left as f32 + nudge) / scale;
    let top = (rect.top as f32 + nudge) / scale;
    let right = (rect.right as f32 - nudge) / scale;
    let bottom = (rect.bottom as f32 - nudge) / scale;
    Bounds::from_corners(point(px(left), px(top)), point(px(right), px(bottom)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_fits_inside_the_gutter() {
        // GPUI's shadow shader bounds the shadow three blur radii beyond the
        // offset shape, so the gutter must cover that full painted extent.
        let extent = SHADOW_BLUR_RADIUS * 3. + SHADOW_OFFSET_Y;
        if SHADOW_INSET > 0. {
            assert!(
                extent <= SHADOW_INSET,
                "shadow tail {extent} would be clipped by the {SHADOW_INSET} px gutter"
            );
        }
    }

    #[test]
    fn clip_partition_matches_the_outside_of_the_rounded_panel_at_every_scale() {
        for scale in [1.0_f32, 1.25, 1.5] {
            let window = Bounds::from_corners(point(px(0.), px(0.)), point(px(140.), px(100.)));
            let panel = Bounds::from_corners(point(px(20.), px(20.)), point(px(120.), px(80.)));
            let rects = shadow_clip_rects(window, panel, scale);
            assert!(!rects.is_empty());

            let win_r = (window.right().as_f32() * scale).ceil() as i32;
            let win_b = (window.bottom().as_f32() * scale).ceil() as i32;
            let pl = (panel.left().as_f32() * scale).floor() as i32;
            let pt = (panel.top().as_f32() * scale).floor() as i32;
            let pr = (panel.right().as_f32() * scale).ceil() as i32;
            let pb = (panel.bottom().as_f32() * scale).ceil() as i32;
            let width = (pr - pl) as f64;
            let height = (pb - pt) as f64;
            let radius = ((CORNER_RADIUS * scale) as f64)
                .min(width / 2.)
                .min(height / 2.);

            for rect in &rects {
                let mask = device_rect_bounds(*rect, scale);
                assert_eq!((mask.left().as_f32() * scale).floor() as i32, rect.left);
                assert_eq!((mask.right().as_f32() * scale).ceil() as i32, rect.right);
                assert_eq!((mask.top().as_f32() * scale).floor() as i32, rect.top);
                assert_eq!((mask.bottom().as_f32() * scale).ceil() as i32, rect.bottom);
            }

            let contains = |x: i32, y: i32| {
                rects
                    .iter()
                    .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            };
            let inside_panel = |x: i32, y: i32| {
                let lx = x as f64 + 0.5 - pl as f64;
                let ly = y as f64 + 0.5 - pt as f64;
                if lx < 0. || ly < 0. || lx >= width || ly >= height {
                    return false;
                }
                let cx = if lx < radius {
                    radius - lx
                } else if lx > width - radius {
                    lx - (width - radius)
                } else {
                    0.
                };
                let cy = if ly < radius {
                    radius - ly
                } else if ly > height - radius {
                    ly - (height - radius)
                } else {
                    0.
                };
                cx * cx + cy * cy <= radius * radius
            };

            for y in 0..win_b {
                for x in 0..win_r {
                    let expected = !inside_panel(x, y);
                    assert_eq!(
                        contains(x, y),
                        expected,
                        "scale={scale} device pixel ({x},{y})"
                    );
                }
            }

            for (i, a) in rects.iter().enumerate() {
                assert!(!a.is_empty());
                for b in &rects[i + 1..] {
                    let overlap = a.left < b.right
                        && b.left < a.right
                        && a.top < b.bottom
                        && b.top < a.bottom;
                    assert!(!overlap, "overlapping shadow clips: {a:?} and {b:?}");
                }
            }
        }
    }
}
