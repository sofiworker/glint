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

## Change text and test it

Add matching message IDs and variables to [English](../crates/glint-ui/locales/en-US.ftl) and [Simplified Chinese](../crates/glint-ui/locales/zh-CN.ftl). [i18n.rs](../crates/glint-ui/src/i18n.rs) registers English first as the fallback. When the language changes, update both the window title and the tray labels.

```powershell
cargo test --locked -p glint-ui --lib
cargo run --locked -p glint-platform --example capture_support
```

The first command checks Fluent resources and drives the panel by accessible role and name in `cpui-test`. The second queries the local Windows API. Verify the real tray separately using the [desktop checklist](../.github/CONTRIBUTING.md).

[Getting started](https://cpui.io/guides/guide/) · [Layout](https://cpui.io/guides/layout/) · [Desktop](https://cpui.io/guides/desktop/) · [Testing](https://cpui.io/guides/testing/)
