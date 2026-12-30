# Changelog

[简体中文](zh-CN.md) · [Documentation](../README.md)

## Unreleased

### Desktop

- Record an unmarked Alt+A selection on one display as a silent H.264 MP4. Pause, resume and stop from the floating bar. Play a completed clip when the viewer is closed. Windows video playback now crops decoder padding to the visible area.
- Wait for the Windows clipboard to accept the screenshot. Retry short conflicts automatically and keep the selection and marks after failure.

- Annotate the frozen region with rectangles, arrows, pen strokes, text and opaque mosaic blocks. Undo and redo marks before opening the editor, copying the selection or saving a new PNG. Direct copy and save leave the viewer untouched.
- Press **Alt+A** on Windows, choose **Screenshot** in the tray or preferences, or use `--screenshot`. Click a highlighted window or drag a custom region. Move it, resize it or use the arrow keys for pixel adjustments. Choose **Edit**, double-click or press Enter to edit. Right-click or press Esc to cancel. Glint asks before replacing unsaved images or active crops. Captures stay in memory until you choose to copy or save them. The button and tray action remain available if the key is taken.

- Move Rotate left and Full screen to the bottom toolbar alongside Crop and zoom. The toolbar and navigation buttons follow the window theme with a subtle translucent background.
- Drag a crop region or select a centered square with **1:1**. Press Enter to apply or Esc to cancel. Copy and PNG export use the selected pixels after applying.
- Correct the display of mirrored JPEGs with EXIF orientation 5 or 7.
- Open **Image information** with Ctrl + I. Flip horizontally or vertically with Ctrl + Shift + H or V. Copy and PNG export use the transformed pixels.
- Check opacity in blocks during loading and finish zoom transitions once all four edges are within half a display pixel of their targets.
- Save a rotated or pasted image as a new PNG with Ctrl + S. Existing files remain unchanged. Closing the viewer or quitting waits for confirmed writes.
- Show the complete toolbar after an image opens without waiting for pointer input. Keyboard and accessibility activation of the zoom, fit and full-screen controls now renews the toolbar's idle timer.
- Browse neighboring files in numeric filename order with the arrow keys. Rotate in memory, copy the full rotated image, or paste an image from the viewer, preferences or tray.

- Open PNG, JPEG, BMP, GIF, WebP, TIFF, ICO and QOI still images in a separate, tray-resident window. Fit, zoom, pan and drop files. Reuse one viewer across picker, command-line and tray requests. Apply JPEG EXIF orientation automatically.
- Preserve grayscale, transparency and 16-bit samples through edits and PNG export. Show the working pixel format and sRGB conversion status in **Image information**.
- Windows builds with the `sdl3` feature now display software-rendered image regions with transparency preserved over the checkerboard.
- The default Windows build now enables SDL3 for the shared image and video surface. The viewer can play supported local video files with OxideAV first and Media Foundation fallback, including pause, resume, replay and full-screen controls.
- The video viewer now has one-second backward and forward seek controls. Seeking restarts the decoder session, drops frames before the requested position and keeps the SDL surface and CPUI controls in the same window.
- If the SDL video surface cannot be created, updated or read, Glint now keeps the last validated frame visible through a CPU RGBA8 recovery raster for the current window.
- Zoom smoothly with the wheel, toolbar, keyboard or double-click. Pinching and dragging stay direct. The viewer reads the Windows animation preference when it opens.
- Image information contains dimensions. Downscaling filters fine detail, folder navigation combines rapid steps, and large JPEGs can show an early preview. Press F11 for an unobstructed full-screen view.
- Start Glint in the Windows tray and reopen preferences from a second launch. If the tray is unavailable, the app opens a window with a quit action.
- Switch between English and Simplified Chinese, and between system, light and dark appearance for the current session.
- Check whether Windows supports screen capture without taking a screenshot.

### Distribution

- Build Windows x64 portable ZIP, NSIS and WiX MSI packages with third-party licenses and SHA-256 checksums. The packages are unsigned.
