# Contributing to Glint

[简体中文](../docs/zh-CN/CONTRIBUTING.md) · [Documentation](../docs/README.md)

Read the [Git conventions](../docs/development/git-conventions.md) before editing. For a new clone, follow the [local hook setup](../docs/development/git-conventions.md#local-checks).

## Reproduce a problem

Include your Windows build, the Glint version or commit, the launch command and the shortest steps that show the issue. Describe the expected and actual results. For layout problems, include display scaling, window size, language and theme. [Remove private data](../docs/privacy.md) from attachments.

## Build locally

Install [rustup](https://rustup.rs/), Visual Studio C++ Build Tools and the Windows SDK. Use the x64 MSVC host. The [toolchain file](../rust-toolchain.toml) selects stable Rust, rustfmt and Clippy. Run commands from the repository root.

```powershell
cargo run --locked -- --show
```

## Where to change code

| Package | Responsibility |
| --- | --- |
| [glint-app](../crates/glint-app/src/main.rs) | Build `glint.exe`, manage the tray and single instance, and connect the panel to system APIs. |
| [glint-core](../crates/glint-core/src/lib.rs) | Define pixel dimensions and clip ranges without OS or UI dependencies. |
| [glint-media](../crates/glint-media/src/lib.rs) | Decode still images, transform pixels and encode PNG copies in safe Rust. |
| [glint-plugin-api](../crates/glint-plugin-api/src/lib.rs) | Define shared plugin families, capabilities and metadata validation without loading plugin code. |
| [glint-ui](../crates/glint-ui/src/lib.rs) | Define the CPUI panel, themes, localized text and interface tests. |
| [glint-platform](../crates/glint-platform/src/lib.rs) | Isolate native APIs and report unavailable backends explicitly. |

Follow the reading order in [AGENTS.md](../AGENTS.md). Consult the [Rust development standards](../docs/development/README.md) and the [CPUI guide](../docs/cpui.md) for UI changes. Use the [review checklist](../docs/development/review.md) before handoff.

## Before review

Run `./scripts/test-local.ps1` after code changes, even without a commit. This runs workspace tests and, on Windows, launches Glint on the interactive desktop. Quit any existing Glint session first. Run `./e2e/run.ps1` for desktop scenarios alone or `./scripts/test-gui.ps1` for offscreen GUI checks. See [local verification](../docs/development/testing.md#local-verification) for Codex Stop and Git hook setup.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
cargo doc --workspace --no-deps --locked
```

For desktop changes, start Glint without arguments, open preferences, close the window and launch Glint again. Confirm that one process remains and that **Quit** ends it. Check [Windows packaging](../release/README.md) separately for distribution changes.

In your pull request, explain the behavior change, list steps you verified and identify untested platforms. Update the [paired documentation](../docs/README.md) and [unreleased notes](../docs/changelog/en.md) for user-visible changes.
