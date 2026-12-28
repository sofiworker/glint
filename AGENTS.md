# Glint development rules

## Language

Write all technical material in English. This includes identifiers, code comments, Rustdoc, `SAFETY` comments, lint justifications, configuration comments, engineering requirements, design documents, build instructions, and review checklists.

Maintain project requirements as English Markdown documents under [docs/development](docs/development/README.md). Keep bilingual READMEs, navigation, user guides, and translations in sync. Preserve localized interface text, accessibility labels, and locale-specific test data. Keep upstream licenses intact and document any formatting or link changes to reference copies.

## Required reading

Read [Git conventions](docs/development/git-conventions.md) before editing or performing Git operations. The [offline Git references](docs/references/git/README.md) cover branch names, commit messages, trunk-based development, worktrees, and hooks.

1. Before making changes, read the [contribution guide](.github/CONTRIBUTING.md), [development standards](docs/development/README.md), [architecture](docs/development/architecture.md), and [coding style](docs/development/coding-style.md).
2. Read every chapter that applies to the change from the table below. Check the [reference index](docs/references/README.md) and look up the cited rules in the [Microsoft Pragmatic Rust Guidelines](docs/references/microsoft/guidelines.md) (`M-*`) and the [Rust API Guidelines checklist](docs/references/rust-api/checklist.md) (`C-*`). Glint adopts the rules specified in its standards and tool configuration.
3. Before handing off work, read [testing and CI](docs/development/testing.md) and use the [review checklist](docs/development/review.md). Report what you verified and what remains untested.

| Change | Read before implementation |
| --- | --- |
| Shared types, public interfaces, or failure paths | [API design](docs/development/api-design.md) and [error handling and privacy](docs/development/error-handling.md) |
| Native APIs, media buffers, or external input | [Safety and FFI](docs/development/safety.md) and [platform integration](docs/development/platform.md) |
| Workers, shutdown, memory, or latency | [Concurrency](docs/development/concurrency.md) and [performance](docs/development/performance.md) |
| Tray, windows, controls, or localization | [CPUI integration](docs/cpui.md) and [UI requirements](docs/development/ui.md) |
| Documentation, packaging, or releases | [Documentation maintenance](docs/README.md) and [Windows releases](release/README.md) |

## Git operations for agents

- Check the current branch, working tree, staged changes, and worktrees before editing. Use a short-lived task branch after initialization. If the repository has no commits, keep the existing checkout intact until the user authorizes the first commit.
- Default to unstaged changes for review. Stage only authorized paths or hunks. Preserve unrelated work, including changes already staged. Inspect the complete staged diff and run the applicable checks before committing.
- Get explicit user authorization for each commit, push, merge, or history rewrite. Permission to edit does not authorize a commit. A commit request does not authorize a push. Never discard work, amend a commit, force-push, or change Git safeguards without a specific request.
- Follow the [commit format](docs/development/git-conventions.md#commit-messages). Use one short English sentence. Never bypass hooks, silence a failing check, or persist an approval. Report blockers and leave the user's changes intact.

## Workspace and dependencies

- Use stable Rust and Edition 2024 as configured in [rust-toolchain.toml](rust-toolchain.toml) and [Cargo.toml](Cargo.toml). Keep `Cargo.lock` under version control.
- Keep members under `crates/`. Inherit workspace metadata, dependency versions, and lints. Prefer modules. Split a crate only for independent reuse, testing, or dependency isolation.
- Check the standard library and existing dependencies first. Review each proposed dependency's source, maintenance, license, targets, default features, and transitive cost. Scope native dependencies to Cargo target tables and implementations to `cfg`. Keep test tools in development dependencies.
- `glint-app` owns the resident process, commands, and tray. `glint-ui` owns CPUI views and localization. `glint-core` owns domain types free of OS handles and UI types. `glint-platform` wraps native capabilities.
- Prioritize Windows and prefer native media APIs. Keep macOS and Linux placeholders explicit. Return an unsupported result for missing backends.

## Rust interfaces and implementation

- Follow the Rust API Guidelines. Use `snake_case` for modules, functions, and variables, `UpperCamelCase` for types and traits, and `SCREAMING_SNAKE_CASE` for constants.
- Start with private visibility. Expose only what callers need. Use enums for mutually exclusive states and newtypes for distinct units, coordinates, and identifiers.
- Make ownership and release points explicit. Borrow read-only inputs as `&str`, slices, or `&Path`. Share or reuse large buffers and avoid hidden copies in hot paths.
- Return `Result` for recoverable failures. Preserve causes and context. Never silently discard failures that affect data or operation results. Use `expect` only for a proven invariant and explain why it holds. Tests may use `unwrap()` for an explicit success condition.
- Document public contracts, side effects, and constraints. Include `# Errors`, `# Panics`, and `# Safety` where applicable. Explain design decisions and invariants in comments.
- Fix lint findings at their source. Scope exceptions to the smallest item and prefer `#[expect(..., reason = "...")]` with a verifiable reason.

## Safety and concurrency

- Keep `#![forbid(unsafe_code)]` in the application, UI, and core crates. Wrap native FFI in safe platform APIs. Justify every `unsafe` block and `unsafe impl` with a `// SAFETY:` comment. Document caller obligations on public unsafe functions.
- Use RAII for handles, locks, and temporary resources. Respect thread affinity during use and cleanup. Release locks before blocking I/O, `await`, or potentially reentrant callbacks.
- Prefer CPUI components, icons, themes, motion, localization, and accessibility support. Move expensive work off the UI thread. Wake the UI with events. Define queue capacity, overload behavior, cancellation, and shutdown order.
- Validate external inputs, dimensions, and lengths. Check arithmetic and memory limits before allocating. Protect originals and unsaved work. Keep screenshots, clipboard contents, and sensitive text out of logs.

## Verification and handoff

After editing application code, UI resources, tests, local verification scripts or build inputs, run `./scripts/test-local.ps1` from the root before handing work back, even when no commit is planned. This runs the full locked workspace tests, including the offscreen GUI suite, then launches the [standalone desktop E2E suite](docs/development/testing.md#desktop-end-to-end-tests) on Windows. Keep desktop scenarios in `e2e/`. Never close a user's Glint instance to make the suite run. Report a blocked or untested desktop run explicitly.

Use `./scripts/test-gui.ps1` to isolate [offscreen GUI checks](docs/development/testing.md#gui-regression-checks) and `./e2e/run.ps1` to isolate desktop checks. Check the result, fix regressions in scope, and rerun after the last change. Report unresolved failures. Do not wait for Git or assume the Codex Stop hook is trusted. Never regenerate an existing visual reference just to make a test pass.

Add tests for behavior changes, including boundaries, failures, and regressions. Keep unit tests near the implementation and integration tests under the member's `tests/` directory. Run applicable checks from the repository root.

```sh
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
cargo doc --workspace --no-deps --locked
```

For optional features, native integrations, or performance changes, verify the relevant feature combinations, target systems, and Release builds. Record the environment, reproduction steps, results, and gaps.

Limit edits to the task and preserve existing work. Keep build artifacts, personal settings, secrets, and generated user data out of commits.
