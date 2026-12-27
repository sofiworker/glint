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

Glint is being built for screen recording and video editing, screenshot redaction, and viewing and editing images. **This development build provides the tray app and preferences.** Capture, playback and editing are still in development.

## Features

- **One instance.** Launch Glint again to open the existing process’s window. Close the window to return to the tray.
- **Session preferences.** Switch between English and Simplified Chinese. Choose the system theme, light mode or dark mode. Your choices last until you quit.
- **Capture support.** Check whether Windows reports support for its screen capture API. The check reads no screen pixels.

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

If the tray is unavailable, Glint opens a window. Closing that window exits the application.

## Contributing

See the [contribution guide](.github/CONTRIBUTING.md) for build and test commands, and the [CPUI guide](docs/cpui.md) for the event loop, layout and translations.

## License

[MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) excludes Anthropic and the other parties defined in Section 2. Third-party dependencies retain their own licenses.
