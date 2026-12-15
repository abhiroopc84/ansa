# gpui_renderer_d3d11 0.3.0 (Ansa patch)

Vendored from the crates.io `gpui_renderer_d3d11` 0.3.0 package (Apache-2.0,
Zed Industries) with a one-line patch in `src/directx_renderer.rs`:

- `IDCompositionDevice::CreateTargetForHwnd(hwnd, false)` -> `true`.

GPUI 0.3 changed the DirectComposition target from topmost to bottom, which
made the launcher's separate bottom host-backdrop target fail with
`DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED`. Keeping GPUI's target topmost
restores the GPUI 0.2.2 coexistence the Windows glass backdrop relies on.
