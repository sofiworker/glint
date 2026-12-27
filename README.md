<div align="center">
  <img src="./.github/assets/brand/mark.svg" width="84" height="84" alt="" />
  <h1>Glint</h1>
  <p><b>A Windows tray app built with Rust and CPUI.</b></p>
  <p>English · <a href="./docs/zh-CN/README.md">简体中文</a></p>
  <p>
    <a href="./docs/README.md">Documentation</a> ·
    <a href="./release/README.md">Build and package</a> ·
    <a href="./docs/changelog/en.md">Changelog</a> ·
    <a href="./docs/privacy.md">Privacy</a>
  </p>
  <p>
    <a href="./.github/workflows/windows.yml"><img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-1263ad?style=flat-square" /></a>
    <a href="./Cargo.toml"><img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-a14b2b?style=flat-square" /></a>
    <a href="./LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/License-MITNC--1.0-087f78?style=flat-square" /></a>
  </p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./.github/assets/readme-en-US-dark.png" />
    <img src="./.github/assets/readme-en-US-light.png" width="624" alt="Glint preferences showing appearance, language and Windows screen capture support" />
  </picture>
</p>

Glint is being built for screen recording and video editing, screenshot redaction, and viewing and editing images. **The image viewer opens PNG, JPEG and BMP, shows image details and lets you rotate, flip and save PNG copies.** Screenshot capture, redaction, recording and video playback are still in development.

## Features

- **One instance.** Launch Glint again to open the existing process’s window. Close the window to return to the tray.
- **Session preferences.** Switch between English and Simplified Chinese. Choose the system theme, light mode or dark mode. Your choices last until you quit.
- **Image viewer.** Open PNG, JPEG or BMP through the file picker, command line, a dropped file or the tray. Zoom at the pointer and drag to pan. The floating toolbar fades when idle. Move the pointer or press Tab to bring it back. Press F11 for full screen and Esc to leave it.
- **Capture support.** Check whether Windows reports support for its screen capture API. The check reads no screen pixels.

## Image controls

The top bar keeps Open, Save PNG copy, Rotate left and More actions visible. Wider windows also show Copy, Image information and full screen. Hover over an icon for its name. The zoom controls fade after 1.6 seconds of inactivity.

Browse PNG, JPEG and BMP files with the arrow buttons or the Left and Right keys. The arrows sit midway along the left and right edges of the canvas in every window size. Hover over either arrow to keep navigation visible while the zoom bar fades. Names sort in numeric order and wrap at both ends. Repeated presses update the destination during loading. Large JPEGs can display a preview before the full image is ready for editing.

| Shortcut | Action |
| --- | --- |
| ← / → | Previous or next file |
| Shift + ← / →, ↑ / ↓ | Pan a zoomed image |
| Ctrl + R / Ctrl + Shift + R | Rotate right or left by 90° |
| Ctrl + Shift + H / Ctrl + Shift + V | Flip horizontally or vertically |
| Ctrl + I | Show image information. Press Esc to dismiss the panel. |
| Ctrl + S | Save the entire image in its current orientation as a new PNG |
| Ctrl + C | Copy the full image in the displayed orientation |
| Ctrl + V | Open a clipboard image from the viewer or preferences |
| Ctrl + 0 / Ctrl + 1 | Fit the window or view at 100% |

Image information shows the source format, current pixel dimensions, transparency and decoded pixel memory. For files it also shows the folder and file size when available.

Rotations and flips stay in memory until you switch images or close the viewer. To keep a copy, press **Ctrl + S** and choose a new filename. Glint adds `.png` if you omit the extension and never replaces an existing file. You can also save images pasted from the tray. Closing the viewer or quitting waits for a confirmed save to finish.

## Getting started

On Windows x64, install [Rust with rustup](https://rustup.rs/) using the MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. From the repository root, run the following command to open preferences immediately.

```powershell
cargo run --locked -- --show
```

For a local portable ZIP, NSIS installer or MSI, see [Windows packaging](release/README.md). Builds are unsigned. The macOS and Linux backends are placeholders.

## Command line

Run these commands from the directory containing `glint.exe`. For source builds, replace `.\glint.exe` with `cargo run --locked --`.

| Command | Result |
| --- | --- |
| `.\glint.exe` | Start in the tray, or open preferences if Glint is already running. |
| `.\glint.exe --show` | Start with preferences visible or bring the existing window forward. |
| `.\glint.exe --quit` | Quit the running instance. If none is running, exit immediately. |
| `.\glint.exe --open` | Open the native image picker. |
| `.\glint.exe photo.png` | Open an image. Relative paths use the launch directory. |

If the tray is unavailable, Glint opens a window. Closing that window exits the application.

## Contributing

See the [contribution guide](.github/CONTRIBUTING.md) for build and test commands, and the [CPUI guide](docs/cpui.md) for the event loop, layout and translations.

## License

[MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) excludes Anthropic and the other parties defined in Section 2. Third-party dependencies retain their own licenses.
