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
| `./e2e/run.ps1` | Windows application with the default SDL3 media path and video scenarios |
| `./e2e/run.ps1 -NoDefaultFeatures` | Windows application with the image-only CPUI reference path |
| `./e2e/run.ps1 -Release` | Same desktop scenarios against the optimized executable |
| `./scripts/test-gui.ps1` | CPUI offscreen interactions and snapshots only |

- **Agent handoff.** Run the local checks before handing off changes. Codex users can optionally configure a Stop hook in `.codex/hooks.json` to run `./scripts/test-local.ps1 -StopHook` from the repository root. Git ignores the local `.codex/` directory. Review the hook in Settings → Hooks or the CLI's `/hooks` before first use and after definition changes. [Hook trust](https://developers.openai.com/codex/hooks/) is separate from project trust. Pending source, test, hook or build changes trigger the working-tree run. On failure the hook requests one continuation. Inspect `target/local-stop.log`, correct the problem and rerun manually. The continuation guard prevents loops.
- **Pre-commit.** Follow [local Git setup](git-conventions.md#local-checks) to enable the [hook](../../.githooks/pre-commit) in each clone. It checks Git policy first. When relevant files have unstaged or untracked changes, the local runner exports the index under `target/` and builds both stages using `target/local-index-build/`. Include the E2E scripts and fixtures in the proposed change. The runner removes the export after testing and leaves the index and working files intact. A nonzero exit blocks the commit.
- **Windows CI.** The hosted workflow runs the workspace and offscreen checks. Record the interactive desktop result separately.

## Desktop end-to-end tests

Use an interactive Windows desktop with a functioning system tray and Windows PowerShell 5.1. Quit Glint first and avoid launching it during the run. The [entry point](../../e2e/run.ps1) asks Cargo for the path of the built `glint.exe`. Test windows and the native save dialog appear briefly. The suite refuses to take over an existing Glint session. A missing desktop, timeout or failed assertion fails the Windows check.

The [scenarios](../../e2e/scenarios.ps1) change language and theme, return to the tray and reactivate the resident process. A second launch forwards a relative filename containing a space. The viewer navigates past a corrupt JPEG, rotates a transparent image, shows the new dimensions and saves a copy through the Windows dialog. The suite checks the PNG format, dimensions, corner pixels and transparency and compares the original file byte for byte. It then reopens the copy, applies a centered square crop, saves a second PNG and checks the crop boundaries, alpha and unchanged input. The suite reopens the viewer for Gray16, Gray8 and RGB8 PNGs, checks the sample layout in the information sheet and verifies the bit depth and color type in each saved PNG header. The last scenario opens a translucent 1920 × 1080 PNG, enters full screen, invokes Zoom in and Fit, exits full screen and saves a copy. It checks the output size, center alpha of 128 and unchanged source. The video scenario then opens the synthetic WebM, pauses, enters and exits full screen, resumes, replays, switches to an image and closes during playback. Quit must end the process successfully.

The screenshot scenario requests a real, in-memory desktop freeze. It starts with `--screenshot` and checks Escape and right-click cancellation in separate sessions. With Glint back in the tray, it gives a solid-color test window focus and sends Alt+A only if Glint reports owning the key. Otherwise it uses `--screenshot`. The driver waits for the synthetic color on the composited desktop before triggering capture. Once the overlay appears, it disposes the fixture and clicks its former position. The selected size must match the original window. It clicks **Reselect**, drags a 40 × 40 region, moves it diagonally by 24 pixels, enlarges it to 48 × 48 and draws an opaque mosaic in one corner. Undo must return the original color and Redo must restore the mask. The driver opens and cancels the native screenshot save dialog and clicks **Edit**. The masked pixels must reach the viewer. Two further 56 × 56 captures use Enter. Keeping the original must leave the dimensions at 48 × 48 and replacing it must change them to 56 × 56. Each pass checks the original color at the center of the viewer, RGBA8 and opaque alpha. For the frozen fixture the driver waits for the hover, press and selection size. It restores the pointer after the toolbar or viewer acknowledges release. Keep the pointer idle while the suite runs. A changed pointer position or foreign target aborts the gesture. A fresh instance runs with the key held by the test driver or another application. The panel must report the conflict and still open the overlay. Closing an overlay must cancel the session. The driver never copies or saves the capture. See [screenshot validation](screenshot-capture.md#verification).

Keep new user flows in `e2e/scenarios.ps1` and process and accessibility helpers in [windows.ps1](../../e2e/windows.ps1). Use named UI Automation controls scoped to the test process and wait for observable results with a deadline. Use synthetic files in the per-run temporary directory. Keep the clipboard, persisted desktop screenshots and user files out of the suite. Scope input to test windows and restore the cursor after a drag. Cleanup stops only processes started by the run and removes its temporary directory.

## Screenshot clipboard and recording checks

The desktop suite also drags a recording region, selects a new MP4 in the native file dialog, confirms that only the ready controls remain and cancels before **Start**. The test folder must contain neither a destination nor a pending MP4. See [recording scope and remaining checks](screen-recording.md#verification).

Run the following opt-in checks separately on an interactive Windows desktop. The first briefly locks the clipboard without accessing data, verifies contention and release, and does not empty or publish anything. The second captures live pixels in memory only. It opens two solid test windows for the exclusion check. Run the two source checks serially.

    cargo test -p glint-platform --locked --features sdl3 busy_system_clipboard -- --ignored
    cargo test -p glint-platform --locked --features sdl3 recording::source -- --ignored --test-threads=1

For an end-to-end synthetic clip, run these PowerShell commands in the same session at the repository root. They create a new test MP4 and run the normal application decoder selection with SDL presentation. The generator never reads the desktop. Use an idle host for the 90-frame timing check. The sample stays in the temporary folder for review.

    $env:GLINT_SYNTHETIC_MP4 = Join-Path $env:TEMP "glint-synthetic-$([guid]::NewGuid()).mp4"
    cargo test -p glint-platform --locked --features sdl3 synthetic_recording_demo -- --ignored --nocapture
    cargo test -p glint-app --locked play_synthetic_recording -- --ignored --nocapture

The ordinary test suite checks native PNG and DIBV5 memory, failure and retry, bounded video geometry, MP4 publication and media timing. With SDL enabled it also checks the Windows decoder's visible area and sample colors. Actual delivery to another application requires a separate disposable clipboard.

## SDL3 software trial

On Windows x64 MSVC, install CMake on `PATH` alongside the usual Visual Studio C++ Build Tools and Windows SDK. The default Windows build uses the [SDL software path](media-surface.md#current-software-path) and builds SDL from source. No separate SDL DLL is required. Run the desktop checks sequentially. `--no-default-features` deliberately excludes SDL and the video provider.

```powershell
cargo test --workspace --all-targets --locked
./e2e/run.ps1 -Release
./e2e/run.ps1 -NoDefaultFeatures -Release
```

The [offscreen viewer tests](../../crates/glint-app/src/surface/viewer_tests.rs) open synthetic Gray8 and RGB8 images and wait for a filtered overview. Clicking the zoom percentage requests the native region directly from SDL. The tests check every visible pixel after the toolbar hides, restore it with Tab and compare the entire frame with a run that rejects an upload and injects a worker blit failure. Transparent RGBA8 views must match the reference composited frame at fit and 100% on both light and dark themes. Playback tests decode a synthetic WebM through OxideAV, upload I420 into SDL, verify borrowed RGBA output, bounded frame coalescing and its counters, pause, cancellation, seek and reopen. Media tests also convert padded I420 and NV12 rows to the same RGBA8 values used by the CPU recovery path, while the application test starts with a disabled presenter and confirms that the CPUI cache remains drawable and is released on detach. The desktop suite checks image controls plus video pause, seek controls, full-screen, resume, replay, image switching and close during playback. Neither suite selects a GPU. Only the selection scenarios and opt-in live source checks read the physical display.

## SDL3 presenter probe

The [standalone presenter probe](probes/sdl-media-surface.cpp) is separate from the Rust viewer's offscreen SDL software renderer. It uses the official SDL 3.4.22 Windows development package and checks one hidden SDL window at a time with the software and D3D11 renderers. The probe creates a still-image texture, updates a streaming RGBA8 texture with four successive frames and updates an NV12 texture with three luma levels. It reads a representative pixel before each present. This checks the prepared-frame presentation boundary. It does not decode a video, schedule timestamps, synchronize audio, exercise CPUI composition or select a requested adapter.

From an x64 Native Tools Command Prompt for Visual Studio, set `SDL_ROOT` to an extracted SDL 3.4.22 VC package and run the following from the repository root.

```bat
set "PROBE_DIR=%TEMP%\glint-sdl-media-probe-%RANDOM%-%RANDOM%"
mkdir "%PROBE_DIR%"
cl /nologo /W4 /EHsc /std:c++17 /O2 /MD ^
  /Fo:"%PROBE_DIR%\sdl-media-surface-probe.obj" ^
  /Fe:"%PROBE_DIR%\sdl-media-surface-probe.exe" ^
  /I"%SDL_ROOT%\include" docs\development\probes\sdl-media-surface.cpp ^
  /link /LIBPATH:"%SDL_ROOT%\lib\x64" SDL3.lib user32.lib gdi32.lib shell32.lib ole32.lib
copy /Y "%SDL_ROOT%\lib\x64\SDL3.dll" "%PROBE_DIR%"
"%PROBE_DIR%\sdl-media-surface-probe.exe"
```

The Windows 11 x64 run on the Radeon 780M passed the still texture, four RGBA8 frames and three NV12 frames on both renderers. Keep this result separate from the CPUI integration and real playback checks.

## GUI regression checks

From the repository root, run the same [PowerShell script](../../scripts/test-gui.ps1) used by the Windows workflow. It runs `cargo test --locked -p glint-ui --all-targets --no-fail-fast` with snapshot recording disabled. It needs no interactive desktop or running Glint process.

```powershell
./scripts/test-gui.ps1
```

The CI GUI step runs before the other workspace tests. On visual failure, download `windows-gui-differences` within seven days. A compile error or interaction failure may produce only console diagnostics.

The [selection tests](../../crates/glint-ui/src/screenshot/tests.rs) cover clipped window previews, overlap order, free drags, resize targets, cross-screen gaps, toolbar placement, focus, confirmation and cancellation. They also check fractional DPI, dark and narrow layouts, toolbar relocation, drawing and typing, undo and redo, simulated dialog results and one-shot clipboard delivery. The [composition tests](../../crates/glint-app/src/screenshot/output.rs) use synthetic pixels to compare editor, clipboard and saved output, verify PNG chunks, test no-overwrite publication on Windows and check opaque masks across tile boundaries. These checks do not write to the system clipboard. [Viewer tests](../../crates/glint-ui/src/viewer/tests.rs) check replacement decisions and active crop retention, including late and failed PNG exports.

The [viewer integration tests](../../crates/glint-ui/tests/viewer_gui.rs) use a synthetic image, deterministic CPUI time, and named accessibility controls. Check light and dark appearance, 100%, 125% and 150% scale, the 560-pixel breakpoint, fullscreen recovery, crop selection and navigation after failure. English Windows frames use exact PNG comparisons. Chinese controls are checked by role and localized name. The built-in test fonts lack Chinese glyphs. Use the [desktop suite](#desktop-end-to-end-tests) for the resident process, image codecs and native save dialog.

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
