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

## Image viewer

The [information sheet](../crates/glint-ui/src/viewer/info.rs) uses CPUI's modal sheet, scrollable content and selectable text. Ctrl + I opens it. Escape dismisses the sheet before leaving full screen or closing the viewer. The worker supplies the WIC format and optional file size. The UI reads current dimensions and the cached alpha scan without opening files. Flips use the same worker as rotation and preserve the viewport.

The [export controls](../crates/glint-ui/src/viewer/export.rs) use CPUI's native save dialog and a shared snapshot. Ctrl + S and **Save PNG copy** start the same operation. The viewer uses `Ui::request_close` so the desktop can defer closing while a confirmed write is pending.

The [task module](../crates/glint-app/src/task.rs) starts Tokio on the first image request. It wakes CPUI after publishing a result. Closing the viewer cancels delivery, so a late decode cannot populate a new window. See [concurrency and shutdown](development/concurrency.md#resident-image-tasks) for queue limits and cancellation.

[Image commands](../crates/glint-ui/src/viewer/actions.rs) dispatch explicit user actions to the [image worker](../crates/glint-app/src/loader.rs). CPUI handles system clipboard exchange on the UI thread. The worker uses the PNG module of the existing `cpui-render` package to encode borrowed pixels or decode an owned clipboard payload. This module is public but hidden from Rustdoc in 0.4.3. Check its API, size limits and alpha round-trip test when upgrading CPUI. CPUI does not return a system clipboard write result.

[Viewer](../crates/glint-ui/src/viewer.rs) keeps file commands in the draggable title bar. Rotate left, Crop, zoom, Fit and Full screen share the bottom toolbar. The toolbar stays visible under the pointer and fades after 1.6 idle seconds elsewhere. Pointer movement or Tab restores it. Downscaling uses the physical output dimensions. A matching WIC preview is reused. Other sizes use CPUI's alpha-weighted area filter `scale_rgba` on the blocking worker. [Motion](../crates/glint-ui/src/motion.rs) owns zoom transitions and the toolbar's idle timer. The viewer samples the Windows animation preference when its window opens.

The [floating controls](../crates/glint-ui/src/viewer/actions.rs) use the active window background at 94% opacity, its border and the standard icon foreground. CPUI draws the same style on the navigation buttons and the edit toolbar.

The [crop canvas](../crates/glint-ui/src/viewer/crop.rs) stores a nonempty selection in source pixels. It shares the display raster and pixel alignment with the normal canvas and leaves room below the image for the controls. Cancel restores the previous viewport. Apply sends the selection and original RGBA buffer to the image worker. The core validates the bounds and copies whole rows of selected pixels.

Run `cargo test --locked --release --workspace --lib zoom_cost -- --ignored --nocapture` to compare 4K and 8K sources in a 1920 × 1080 offscreen window. The [probe](../crates/glint-ui/src/viewer/tests.rs) warms up once, then measures 96 zoom frames at simulated 60 Hz and 96 pointer moves at 100% per source. It includes offscreen snapshots and excludes decoding, desktop composition and display latency.

## Change text and test it

Add matching message IDs and variables to [English](../crates/glint-ui/locales/en-US.ftl) and [Simplified Chinese](../crates/glint-ui/locales/zh-CN.ftl). [i18n.rs](../crates/glint-ui/src/i18n.rs) registers English first as the fallback. When the language changes, update both the window title and the tray labels.

```powershell
cargo test --locked -p glint-ui --lib
cargo run --locked -p glint-platform --example capture_support
```

The first command checks Fluent resources and drives the panel by accessible role and name in `cpui-test`. The second queries the local Windows API. Verify the real tray separately using the [desktop checklist](../.github/CONTRIBUTING.md).

[Getting started](https://cpui.io/guides/guide/) · [Layout](https://cpui.io/guides/layout/) · [Desktop](https://cpui.io/guides/desktop/) · [Testing](https://cpui.io/guides/testing/)
