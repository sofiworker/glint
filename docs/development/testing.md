# Testing and CI

Run the same checks as the [Windows workflow](../../.github/workflows/windows.yml) from the repository root.

```sh
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
cargo doc --workspace --no-deps --locked
```

`--all-targets` includes Cargo targets such as libraries, binaries, and examples for the current platform. Run documentation examples separately and build the documentation to check API links. Test supported feature combinations when optional features change. For native or performance changes, run `cargo build --workspace --release --locked` and exercise the affected paths.

## Local verification

Run [the local checks](../../scripts/test-local.ps1) from the root after the last change. The first stage runs the locked workspace tests including CPUI snapshots with recording disabled. On Windows, the second stage runs the separate desktop suite. A failure stops the run. Other operating systems report that desktop checks are unavailable.

| Command | Scope |
| --- | --- |
| `./scripts/test-local.ps1` | Working tree, including new files |
| `./scripts/test-local.ps1 -Staged` | Proposed commit, without creating a commit |
| `./e2e/run.ps1` | Real Windows application only |
| `./e2e/run.ps1 -Release` | Same desktop scenarios against the optimized executable |
| `./scripts/test-gui.ps1` | CPUI offscreen interactions and snapshots only |

- **Agent handoff.** Run the local checks before handing off changes. Codex users can optionally configure a Stop hook in `.codex/hooks.json` to run `./scripts/test-local.ps1 -StopHook` from the repository root. Git ignores the local `.codex/` directory. Review the hook in Settings → Hooks or the CLI's `/hooks` before first use and after definition changes. [Hook trust](https://developers.openai.com/codex/hooks/) is separate from project trust. Pending source, test, hook or build changes trigger the working-tree run. On failure the hook requests one continuation. Inspect `target/local-stop.log`, correct the problem and rerun manually. The continuation guard prevents loops.
- **Pre-commit.** Follow [local Git setup](git-conventions.md#local-checks) to enable the [hook](../../.githooks/pre-commit) in each clone. It checks Git policy first. When relevant files have unstaged or untracked changes, the local runner exports the index under `target/` and builds both stages using `target/local-index-build/`. Include the E2E scripts and fixtures in the proposed change. The runner removes the export after testing and leaves the index and working files intact. A nonzero exit blocks the commit.
- **Windows CI.** The hosted workflow runs the workspace and offscreen checks. Record the interactive desktop result separately.

## Desktop end-to-end tests

Use an interactive Windows desktop with a functioning system tray and Windows PowerShell 5.1. Quit Glint first and avoid launching it during the run. The [entry point](../../e2e/run.ps1) asks Cargo for the path of the built `glint.exe`. Test windows and the native save dialog appear briefly. The suite refuses to take over an existing Glint session. A missing desktop, timeout or failed assertion fails the Windows check.

The [scenarios](../../e2e/scenarios.ps1) change language and theme, return to the tray and reactivate the resident process. A second launch forwards a relative filename containing a space. The viewer navigates past a corrupt JPEG, rotates a transparent image, shows the new dimensions and saves a copy through the Windows dialog. The suite checks the PNG format, dimensions, corner pixels and transparency and compares the original file byte for byte. It then reopens the copy, applies a centered square crop, saves a second PNG and checks the crop boundaries, alpha and unchanged input. Quit must end the process successfully.

Keep new user flows in `e2e/scenarios.ps1` and process and accessibility helpers in [windows.ps1](../../e2e/windows.ps1). Use named UI Automation controls scoped to the test process and wait for observable results with a deadline. Use synthetic files in the per-run temporary directory. Keep the clipboard, screenshots and user files out of the suite. Cleanup stops only processes started by the run and removes its temporary directory.

## GUI regression checks

From the repository root, run the same [PowerShell script](../../scripts/test-gui.ps1) used by the Windows workflow. It runs `cargo test --locked -p glint-ui --all-targets --no-fail-fast` with snapshot recording disabled. It needs no interactive desktop or running Glint process.

```powershell
./scripts/test-gui.ps1
```

The CI GUI step runs before the other workspace tests. On visual failure, download `windows-gui-differences` within seven days. A compile error or interaction failure may produce only console diagnostics.

The [viewer integration tests](../../crates/glint-ui/tests/viewer_gui.rs) use a synthetic image, deterministic CPUI time, and named accessibility controls. Check light and dark appearance, 100%, 125% and 150% scale, the 560-pixel breakpoint, fullscreen recovery, crop selection and navigation after failure. English Windows frames use exact PNG comparisons. Chinese controls are checked by role and localized name. The built-in test fonts lack Chinese glyphs. Use the [desktop suite](#desktop-end-to-end-tests) for the resident process, WIC and native save dialog.

Compare `*.new.png` and the red marks in `*.diff.png` with the [reviewed references](../../crates/glint-ui/tests/snapshots/windows/). Never commit generated differences. For an intentional design change, inspect the new frame first, then record only the affected case in a separate shell. Replace the test name as needed. Rerun the normal suite and review the reference change.

```powershell
$env:CPUI_UPDATE_SNAPSHOTS = '1'
try {
    cargo test --locked -p glint-ui --test viewer_gui dark_high_dpi_menu_fits_and_dismisses -- --exact
} finally {
    Remove-Item Env:CPUI_UPDATE_SNAPSHOTS
}
./scripts/test-gui.ps1
```

## Automated checks

| Tool | Workspace policy |
| --- | --- |
| rustfmt | Use Rust Edition 2024 and style edition 2024. |
| rustc | Reject unused must-use results and implicit unsafe operations in unsafe functions. |
| Clippy | Check safety comments, safety contracts, error and panic documentation, unexplained lint allowances, production `unwrap`, debug macros, and unfinished implementation macros. |
| rustdoc | Reject broken intra-doc links. |

Members must inherit lints through `workspace = true` under `[lints]`. Clippy treats warnings as errors in CI through `-D warnings`. Reviewers must still verify that safety comments are accurate, queues are bounded, and exported redactions cannot be reversed.

## Test coverage

- Keep unit tests close to the implementation. Cover success, boundaries, and errors. For fixes, reproduce the failure with an assertion and then verify the fix.
- Test cross-module behavior through public interfaces in each member's `tests/` directory. Pure logic tests must run independently of the desktop, system locale, and execution order.
- Drive UI tests through accessible controls. Record the system, inputs, actions, outputs, and recovery steps for native tests. Use synthetic content for privacy tests.
- For packaging changes, check the executable, notices, installers, and checksums against the [release guide](../../release/README.md). Record package creation and actual installation tests separately.

Related rules include [`M-INTEGRATION-TESTS`](../references/microsoft/guidelines.md#M-INTEGRATION-TESTS), [`M-TAUTOLOGICAL-TESTS`](../references/microsoft/guidelines.md#M-TAUTOLOGICAL-TESTS), and [`C-EXAMPLE`](https://rust-lang.github.io/api-guidelines/documentation.html#c-example).

[Development standards](README.md) · [References](../references/README.md)
