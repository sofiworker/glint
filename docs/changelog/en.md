# Changelog

[简体中文](zh-CN.md) · [Documentation](../README.md)

## Unreleased

### Desktop

- Move Rotate left and Full screen to the bottom toolbar alongside Crop and zoom. The toolbar and navigation buttons follow the window theme with a subtle translucent background.
- Drag a crop region or select a centered square with **1:1**. Press Enter to apply or Esc to cancel. Copy and PNG export use the selected pixels after applying.
- Correct the display of mirrored JPEGs with EXIF orientation 5 or 7.
- Open **Image information** with Ctrl + I. Flip horizontally or vertically with Ctrl + Shift + H or V. Copy and PNG export use the transformed pixels.
- Check opacity in blocks during loading and finish zoom transitions once all four edges are within half a display pixel of their targets.
- Save a rotated or pasted image as a new PNG with Ctrl + S. Existing files remain unchanged. Closing the viewer or quitting waits for confirmed writes.
- Show the complete toolbar after an image opens without waiting for pointer input.
- Browse neighboring files in numeric filename order with the arrow keys. Rotate in memory, copy the full rotated image, or paste an image from the viewer, preferences or tray.

- Open PNG, JPEG and BMP images in a separate, tray-resident window. Fit, zoom, pan and drop files. Reuse one viewer across picker, command-line and tray requests. Apply JPEG EXIF orientation through Windows Imaging Component.
- Zoom smoothly with the wheel, toolbar, keyboard or double-click. Pinching and dragging stay direct. The viewer reads the Windows animation preference when it opens.
- Image information contains dimensions. Downscaling filters fine detail, folder navigation combines rapid steps, and large JPEGs can show an early preview. Press F11 for an unobstructed full-screen view.
- Start Glint in the Windows tray and reopen preferences from a second launch. If the tray is unavailable, the app opens a window with a quit action.
- Switch between English and Simplified Chinese, and between system, light and dark appearance for the current session.
- Check whether Windows supports screen capture without taking a screenshot.

### Distribution

- Build Windows x64 portable ZIP, NSIS and WiX MSI packages with third-party licenses and SHA-256 checksums. The packages are unsigned.
