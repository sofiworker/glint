# Privacy

[简体中文](zh-CN/privacy.md) · [Documentation](README.md)

## What the app reads

Glint uses system language and appearance preferences at startup. When you open the panel, it calls [Windows Graphics Capture](../crates/glint-platform/src/windows/capture.rs) to ask whether the API is available. The call does not start a capture session or request screen pixels. A positive result says nothing about the ability to record a particular window.

## What stays on the device

- A second launch forwards its arguments and working directory to the local instance through CPUI Desktop. Glint checks for `--quit` and otherwise opens the panel.
- Language and appearance choices live in memory until the process exits. The current app writes no preference file, capture history or media library.
- The app has no telemetry, automatic update check or upload feature. Building and packaging can download dependencies and tools.

## Reporting a problem

Tray creation, icon decoding and capture support errors can appear on standard error in a development build. Review logs and screenshots for account names, private paths, tokens and screen content before sharing. See [Contributing](../.github/CONTRIBUTING.md).
