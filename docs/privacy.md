# Privacy

[简体中文](zh-CN/privacy.md) · [Documentation](README.md)

## What the app reads

Glint uses system language and appearance preferences at startup. When you open the panel, it calls [Windows Graphics Capture](../crates/glint-platform/src/windows/capture.rs) to ask whether the API is available. The call does not start a capture session or request screen pixels. A positive result says nothing about the ability to record a particular window.

On Windows, Glint registers **Alt+A** with the operating system. Glint receives a shortcut notification without monitoring the keyboard stream. Starting a screenshot through the shortcut, tray, panel or `--screenshot` reads all active desktop sources into memory, including visible private information outside the eventual selection. Mirrored outputs share one source. To highlight windows, Glint checks visibility and frame bounds once per capture. It keeps only rectangles for selection, without requesting titles or reading hidden window contents. Cancelling the selection releases the frozen images. **Edit** sends only the selected, flattened pixels to the editor. If the current image has unsaved work, the new selection remains in memory until you accept or dismiss the replacement prompt.

During selection, the original pixels and undo history, including typed labels, stay in memory. **Mosaic** replaces covered pixels with an opaque pattern independent of the original colors. Check the edges of every sensitive area. Opening the editor, copying or saving merges the marks into the selected pixels and excludes the history. Cancelling a save dialog or encountering a recoverable export failure keeps the selection available for another attempt. No file or clipboard image is created automatically.

**Record region** releases the frozen screenshots and prepares a separate recording. Only **Start** opens live capture. Windows Graphics Capture receives the selected monitor in full. Glint copies the fixed rectangle to system memory for encoding. Visible notifications, the pointer and other windows crossing the region may be included. Window snapping selects coordinates and cannot track or isolate an application. No screenshot masks apply to live footage. Glint asks Windows to exclude the floating controls and refuses to start if the request fails. This setting is not a privacy guarantee. Pause closes live capture and resume opens a new session. The recording has no system sound or microphone track.

## What stays on the device

- **Start** creates a temporary MP4 in your chosen folder. Glint finishes and renames it on stop or normal quit. A conflict can leave the finished video under its temporary name. A crash or failed cleanup can leave an incomplete clip. Treat these files as sensitive, especially in synced folders.
- **Save screenshot as PNG** writes just the marked selection to a new file. **Save PNG copy** in the viewer writes the full image, including transparent pixels and areas outside the viewport. Glint writes a temporary file in the chosen folder and renames it after encoding. It does not copy source metadata. An interrupted process or failed cleanup can leave a temporary file in that folder.
- A second launch forwards its arguments and working directory to the local instance through CPUI Desktop. Glint can open a file, start screenshot selection, show the image picker, open preferences or quit.
- When you browse to the next or previous image, Glint caches image names from the current folder in memory until the viewer closes. It skips subfolders and tries the next candidate if decoding fails. It decodes images locally and reads the file size for the information panel. The panel can show the folder path. Rotation and flipping change only the current in-memory image.
- Glint requests an image from the system clipboard only when you paste. Copying a screenshot publishes the flattened selection as PNG and a Windows bitmap. If opening the clipboard fails, the previous contents remain. Windows can accept one format and reject the second after clearing the old contents. A reported write failure can therefore leave a partial copy. Copying from the viewer uses the full image in its current orientation, including areas outside the visible window. Other apps and Windows clipboard history or sync may retain copies.
- Language and appearance choices live in memory until the process exits. The current app writes no preference file, capture history or media library.
- The app has no telemetry, automatic update check or upload feature. Building and packaging can download dependencies and tools.

## Reporting a problem

Tray creation, icon decoding and capture support errors can appear on standard error in a development build. Review logs and screenshots for account names, private paths, tokens and screen content before sharing. See [Contributing](../.github/CONTRIBUTING.md).
