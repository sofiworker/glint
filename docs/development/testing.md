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

## GUI regression checks

From the repository root, run the same [PowerShell script](../../scripts/test-gui.ps1) used by the Windows workflow. It runs `cargo test --locked -p glint-ui --all-targets --no-fail-fast` with snapshot recording disabled. It needs no interactive desktop or running Glint process.

```powershell
./scripts/test-gui.ps1
```

- **Agent handoff.** Run after code changes even if no commit is planned. The [project Stop hook](../../.codex/hooks.json) checks for pending tracked, staged and new files under `crates/` or relevant build inputs. Review and trust it in Codex Settings → Hooks or the CLI's `/hooks` before first use and after definition changes. [Codex hook trust](https://developers.openai.com/codex/hooks/) is separate from trusting a project. A failed check requests one continuation. Read `target/gui-stop.log`, fix the issue and rerun manually. The continuation guard prevents loops.
- **Pre-commit.** The [hook](../../.githooks/pre-commit) runs after the Git policy checks. If relevant files are partially staged or untracked, `-Staged` exports the index to a temporary directory under `target/` and uses a separate Cargo cache in `target/gui-index-build/`. The export is deleted after testing. A nonzero exit stops the commit. No files are stashed or staged.
- **Windows CI.** The GUI step runs before the other workspace tests. On visual failure, download `windows-gui-differences` within seven days. A compile error or interaction failure may produce only console diagnostics.

The [viewer integration tests](../../crates/glint-ui/tests/viewer_gui.rs) use a synthetic image, deterministic CPUI time, and named accessibility controls. Check light and dark appearance, 100%, 125% and 150% scale, the 560-pixel breakpoint, fullscreen recovery and navigation after failure. English Windows frames use exact PNG comparisons. Chinese controls are checked by role and localized name. The built-in test fonts lack Chinese glyphs. Native WIC, tray and file dialogs still need separate Windows checks.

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
