# Glint Rust development standards

[中文目录](../zh-CN/development/README.md) · [Contributing](../../.github/CONTRIBUTING.md) · [Sources and licenses](../references/README.md)

These standards cover all six crates, their build scripts, tests, and examples. Start with [AGENTS.md](../../AGENTS.md) for the required reading order. Consult the relevant chapters before editing and record verification evidence during review.

The capture, editing and export chapters distinguish implemented behavior from planned checks. See the [project README](../../README.md) for the features currently available.

| Area | Review criteria |
| --- | --- |
| [Git conventions](git-conventions.md) | Check the branch and staged diff, preserve existing changes, and obtain explicit authorization for Git operations. |
| [Workspace](architecture.md) | Keep crates under `crates/`. Inherit workspace metadata, versions and lints. Keep platform dependencies target-specific and test dependencies out of the application. |
| [Media and native plugins](media-plugins.md) | Review built-in codecs, the DLL and SO interfaces, frame ownership and the migration path for images, video and capture. |
| [Unified plugin system](plugin-system.md) | Review the shared plugin host model, media and storage capability families, permissions, isolation and lifecycle boundaries. |
| [On-demand image decoding and display](image-pipeline.md) | Review the proposed document lifetime, decode requests, color handling and CPUI extension options. |
| [Media surface design](media-surface.md) | Review CPU presentation, integrated and discrete GPU selection, CPUI overlays and recovery after device loss. |
| [CPUI external media layer proposal](cpui-external-media-layer.md) | Review the local upstream issue draft, composition contract and acceptance checks for external media under CPUI controls. |
| [Style](coding-style.md) | Use stable Rust 2024 and rustfmt. Scope lint exceptions to the smallest item and explain the invariant. |
| [Public API](api-design.md) | Use domain types for dimensions, time and coordinates. Document errors, panics and safety conditions where relevant. |
| [Failure handling](error-handling.md) | Preserve error causes and unsaved work. Release builds abort on panic. Keep user content out of logs. |
| [Safety](safety.md) | Isolate unsafe native calls in the platform crate. Justify each unsafe block, validate lengths and close resources on their owning thread when required. |
| [Concurrency](concurrency.md) | Bound queues, define overload behavior, support cancellation and avoid blocking the UI or holding locks through callbacks. |
| [Performance](performance.md) | Measure Release builds on Windows. Compare idle, capture, editing and export separately. Reuse frame storage. |
| [Platform](platform.md) | Prefer native Windows media APIs. Distinguish support, authorization and successful operation. Keep macOS and Linux placeholders explicit. |
| [Interface](ui.md) | Use CPUI components, icons, theme tokens, localization and accessible controls. Keep system calls out of layout. |
| [Testing](testing.md) | Add boundary and failure tests. Run the [workspace checks](../../.github/CONTRIBUTING.md) and verify native behavior on the affected OS. |
| [Screenshot capture and selection](screenshot-capture.md) | Review shortcut registration, display topology, frozen selection, markup, redaction and direct output. |
| [Region recording](screen-recording.md) | Check explicit start, monitor identity, control exclusion, media time, pause, shutdown, publication and playback. |
| [Review](review.md) | Report the change, evidence, reproduction steps, limitations and skipped checks. |

## Applying the standards

- **Must** marks a requirement. Enforce applicable checks through [Cargo.toml](../../Cargo.toml), [clippy.toml](../../clippy.toml), and [rustfmt.toml](../../rustfmt.toml). Verify the remaining requirements in review.
- **Prefer** indicates the default approach. Explain the constraints, benefits, and validation results for alternatives. For example, allocator changes and CPU specialization need measurements on the target hardware.
- Look up `M-*` rules in the [Microsoft guidelines](../references/microsoft/guidelines.md) and `C-*` rules in the [Rust API checklist](../references/rust-api/checklist.md). Only the rules adopted here apply to Glint. Consult the [Rust Reference](https://doc.rust-lang.org/reference/behavior-considered-undefined.html) for language safety constraints.

## Maintaining the standards

Write requirements in English Markdown. Keep [AGENTS.md](../../AGENTS.md), tool settings, the [Windows workflow](../../.github/workflows/windows.yml), and links in both language editions of the contribution guide in sync. Try new lints across the workspace first. Describe the problem each lint prevents and where it applies. Resolve findings individually and avoid global exemptions.

The workflow rejects Clippy warnings and runs documentation tests and rustdoc separately. Validate runtime media support on the target system.
