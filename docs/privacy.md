# Privacy

[简体中文](zh-CN/privacy.md) · [Documentation](README.md)

## What the app reads

Glint uses system language and appearance preferences at startup. When you open the panel, it calls [Windows Graphics Capture](../crates/glint-platform/src/windows/capture.rs) to ask whether the API is available. The call does not start a capture session or request screen pixels. A positive result says nothing about the ability to record a particular window.

## What stays on the device

- **Save PNG copy** writes the full image, including transparent pixels and areas outside the viewport. Glint writes a temporary file in the chosen folder and renames it after encoding. It does not copy source metadata. An interrupted process or failed cleanup can leave a temporary file in that folder.
- A second launch forwards its arguments and working directory to the local instance through CPUI Desktop. Glint can open a file, show the image picker, open preferences or quit.
- When you browse to the next or previous image, Glint caches image names from the current folder in memory until the viewer closes. It skips subfolders and tries the next candidate if decoding fails. It decodes images locally and reads the file size for the information panel. The panel can show the folder path. Rotation and flipping change only the current in-memory image.
- Glint requests an image from the system clipboard only when you paste. Copy replaces the clipboard with the full image in its current orientation, including areas outside the visible window. Other apps and Windows clipboard history or sync may retain copies.
- Language and appearance choices live in memory until the process exits. The current app writes no preference file, capture history or media library.
- The app has no telemetry, automatic update check or upload feature. Building and packaging can download dependencies and tools.

## Reporting a problem

Tray creation, icon decoding and capture support errors can appear on standard error in a development build. Review logs and screenshots for account names, private paths, tokens and screen content before sharing. See [Contributing](../.github/CONTRIBUTING.md).
