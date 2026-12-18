# gpui_platform_windows (patched)

Upstream crate: `gpui_platform_windows` 0.3.0 from Zed Industries
(<https://github.com/zed-industries/gpui>), Apache-2.0. The license text is in
[`LICENSE-APACHE`](LICENSE-APACHE).

## Patch

`src/window.rs`, `PlatformWindow::set_background_appearance`:

- `WindowBackgroundAppearance::Blurred` uses the legacy acrylic accent
  (`ACCENT_ENABLE_ACRYLICBLURBEHIND`) for ordinary windows such as Settings and
  as the fallback when the launcher's custom glass-backdrop compositor is not
  available. The launcher itself uses a companion `Windows.UI.Composition`
  HostBackdropBrush window clipped to the same rounded geometry as its GPUI
  panel, so it keeps the 16 px silhouette without DWM system-radius corners or
  a GDI window region.
- `Transparent` and `Opaque` clear both the DWM backdrop and the legacy accent,
  so switching away from glass never leaves a stale blur behind.
- Pop-up windows are created as `WS_POPUP` so their native rectangle has no
  non-client frame; the launcher keeps its own transparent shadow gutter around
  the rounded panel.
- Windows 10 and older Windows 11 builds keep upstream's legacy accent path.
