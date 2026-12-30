# CPUI integration

[简体中文](zh-CN/cpui.md) · [Documentation](README.md)

## Follow a launch

1. [main.rs](../crates/glint-app/src/main.rs) starts the desktop application. Release builds on Windows use the GUI subsystem.
2. [desktop.rs](../crates/glint-app/src/desktop.rs) acquires the single instance before starting CPUI. The instance and tray share the desktop ID `io.github.sofiworker.glint` with the [package configuration](../crates/glint-app/Cargo.toml).
3. `run_in_background` starts without a window. `App::update` creates the tray and registers wakeups. A tray action or another launch can open the panel without polling.
4. Opening the panel runs the capability query. Closing it releases the window. The process stays alive while the tray is available.

## Change the panel

[panel.rs](../crates/glint-ui/src/panel.rs) keeps preferences in the application state. Keep operating system queries out of the drawing callback. CPUI can evaluate the layout more than once in a frame.

Settings use a row when the container has at least 360 logical pixels of available width. Below that threshold, labels move above their controls. Only the body scrolls. The footer keeps the exit action accessible.

Use CPUI theme tokens and named controls. The light and dark accents are set in `Panel::options`. Use `cpui-icons` for actions. The [brand guide](../.github/assets/brand/README.md) explains how to regenerate the [application icons](../crates/glint-app/assets/).

## Screenshot selection

On Windows the resident instance registers `Alt+A` with CPUI Desktop. The panel and tray show the binding only on success. They share the same action with `--screenshot`. The [application session](../crates/glint-app/src/screenshot.rs) freezes each source on a worker before creating any windows. The [selection view](../crates/glint-ui/src/screenshot.rs) shares a physical rectangle across the borderless windows. It previews visible window bounds, draws the mask and resize handles, and places a single toolbar on the display containing the largest selected area. The [toolbar](../crates/glint-ui/src/screenshot/toolbar.rs) offers drawing tools, color, undo, redo, file and clipboard actions. It moves out of the way during a stroke. **Edit**, Enter on the canvas, or double-click with no drawing tool active sends the selection to the viewer. Right-click or Escape discards a draft first, then cancels the session. Closing one overlay cancels the selection.

The same [drawing code](../crates/glint-ui/src/screenshot/paint.rs) paints the live overlay and the worker's offscreen tiles at source resolution. Copy and save use the flattened selection directly. CPUI owns the native file dialog. The screenshot worker submits PNG and DIBV5 through the [Windows publisher](../crates/glint-platform/src/windows/clipboard.rs). A busy clipboard leaves the selection and marks available for retry. A CPUI alert protects unsaved images and active crops before replacement. The viewer takes the finished frame without a file or clipboard exchange. See [display mapping and limits](development/screenshot-capture.md).

**Record region** takes an unmarked rectangle from one screen into a [floating bar](../crates/glint-ui/src/recording.rs). Glint closes the frozen windows first and requests capture exclusion for the bar. Start, pause, resume, stop and playback are explicit actions. The worker wakes CPUI on state changes and finalization. See [recording](development/screen-recording.md).

## Image viewer

Glint uses [`custom_area`](https://cpui.io/components/custom-area/) and `App::paint`. In CPUI 0.4.3, [`Frame::pixels` and `pixels_scaled`](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui-render/src/draw/frame.rs#L408-L450) take packed RGBA8 with straight alpha. [`Bitmap::from_png`](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui/src/ui/image.rs#L69-L96) can decode a grayscale PNG, but the bitmap holds RGBA8. See the [input checks and proposed extensions](development/image-pipeline.md#cpui-043-and-extension-options).

The default Windows build enables the sdl3 feature. SDL renders still-image regions and timed video frames on an offscreen software surface. Still-image output is copied into the display cache, while video output is borrowed synchronously during the CPUI paint callback. CPUI composites the media below the checkerboard and controls. Native Gray8, RGB8 and RGBA8 regions go directly to SDL. Resampling stays on the worker. If video surface creation, upload or readback fails, a cancellable worker converts the latest validated I420/NV12 frame to an owned RGBA8 cache, then CPUI continues painting from that cache. Closing the viewer drops both caches. Editing and export retain the source pixels. Video seek buttons restart the current decoder session at a bounded one-second step and preserve one presentable frame while paused. --no-default-features keeps the image-only CPUI reference path for diagnostics.

The [standalone renderer probe](development/media-surface.md#presenter-feasibility-check) tested still, RGBA8 and NV12 textures on software and D3D11. The [child-window studies](development/media-surface.md#cpui-composition-and-input) document why direct presentation beneath translucent controls still needs an external layer.

The [CPUI external media layer proposal](development/cpui-external-media-layer.md) is a local upstream issue draft with a minimal reproducer, explicit non-goals and acceptance checks. No issue or pull request has been opened.

The [information sheet](../crates/glint-ui/src/viewer/info.rs) uses CPUI's modal sheet, scrollable content and selectable text. Ctrl + I opens it. Escape dismisses the sheet before leaving full screen or closing the viewer. The worker supplies the detected format, working pixel layout, color profile status and optional file size. The UI reads current dimensions and the cached alpha scan without opening files. Flips use the same worker as rotation and preserve the viewport.

The [export controls](../crates/glint-ui/src/viewer/export.rs) use CPUI's native save dialog and a shared snapshot. Ctrl + S and **Save PNG copy** start the same operation. The viewer uses `Ui::request_close` so the desktop can defer closing while a confirmed write is pending.

The [task module](../crates/glint-app/src/task.rs) starts Tokio on the first image request. It wakes CPUI after publishing a result. Closing the viewer cancels delivery, so a late decode cannot populate a new window. See [concurrency and shutdown](development/concurrency.md#resident-image-tasks) for queue limits and cancellation.

[Image commands](../crates/glint-ui/src/viewer/actions.rs) dispatch explicit user actions to the [image worker](../crates/glint-app/src/loader.rs). CPUI handles system clipboard exchange on the UI thread. The worker uses the PNG module of the existing `cpui-render` package to encode borrowed pixels or decode an owned clipboard payload. This module is public but hidden from Rustdoc in 0.4.3. Check its API, size limits and alpha round-trip test when upgrading CPUI. CPUI does not return a system clipboard write result.

[Viewer](../crates/glint-ui/src/viewer.rs) keeps file commands in the draggable title bar. Rotate left, Crop, zoom, Fit and Full screen share the bottom toolbar. The toolbar stays visible under the pointer and fades after 1.6 idle seconds elsewhere. Pointer movement or Tab restores it. Activating a zoom, fit or full-screen control renews the idle timer even without pointer movement. Downscaling uses the physical output dimensions. The worker reuses a matching JPEG preview, filters eligible RGBA8 sources with CPUI and converts other layouts directly to a [display raster](../crates/glint-media/src/display.rs) at the requested size. Zoomed views of these layouts convert the visible region with a small margin for panning. [Motion](../crates/glint-ui/src/motion.rs) owns zoom transitions and the toolbar's idle timer. The viewer samples the Windows animation preference when its window opens.

The [floating controls](../crates/glint-ui/src/viewer/actions.rs) use the active window background at 94% opacity, its border and the standard icon foreground. CPUI draws the same style on the navigation buttons and the edit toolbar.

The [crop canvas](../crates/glint-ui/src/viewer/crop.rs) stores a nonempty selection in source pixels. It shares the display raster and pixel alignment with the normal canvas and leaves room below the image for the controls. Cancel restores the previous viewport. Apply sends the selection and original pixel buffer to the image worker. The [media crate](../crates/glint-media/src/frame.rs) validates the bounds and copies whole rows of selected pixels.

Run `cargo test --locked --release --workspace --lib zoom_cost -- --ignored --nocapture` to compare 4K and 8K sources in a 1920 × 1080 offscreen window. The [probe](../crates/glint-ui/src/viewer/tests.rs) warms up once, then measures 96 zoom frames at simulated 60 Hz and 96 pointer moves at 100% per source. It includes offscreen snapshots and excludes decoding, desktop composition and display latency.

## Change text and test it

Add matching message IDs and variables to [English](../crates/glint-ui/locales/en-US.ftl) and [Simplified Chinese](../crates/glint-ui/locales/zh-CN.ftl). [i18n.rs](../crates/glint-ui/src/i18n.rs) registers English first as the fallback. When the language changes, update both the window title and the tray labels.

```powershell
cargo test --locked -p glint-ui --lib
cargo run --locked -p glint-platform --example capture_support
```

The first command checks Fluent resources and drives the panel by accessible role and name in `cpui-test`. The second queries the local Windows API. Verify the real tray separately using the [desktop checklist](../.github/CONTRIBUTING.md).

[Getting started](https://cpui.io/guides/guide/) · [Layout](https://cpui.io/guides/layout/) · [Desktop](https://cpui.io/guides/desktop/) · [Testing](https://cpui.io/guides/testing/)
