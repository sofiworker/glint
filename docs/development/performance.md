# Performance and resource budgets

## Estimate before measuring

A tightly packed 3840 × 2160 BGRA8 frame takes 33,177,600 bytes, about 31.64 MiB. Three full copies take about 94.92 MiB before row padding, textures, and encoder buffers. Include peak CPU and GPU memory when sizing queues.

- Pass textures through native media pipelines or reuse buffers. Document why readback is necessary and how often it occurs. Wait for consumers to finish reading before returning a buffer to its pool.
- Keep the source image separate from edit commands. Update only affected regions during a drag. Prefer commands or local deltas for undo. Define capacity and eviction policies for full-image snapshots.
- Redraw static views on demand. Avoid repeated icon decoding, full-image scaling, or per-frame log formatting for status updates.

## What to measure

| Scenario | Record |
| --- | --- |
| Idle tray and repeated panel open/close cycles | Observation time, CPU usage, private memory, handle count, and changes after closing the window |
| Capture and editing | Resolution, scaling, first-frame latency, interaction latency distribution, and full-frame copy count |
| Recording and export | Frame rate, duration, audio/video drift, dropped frames, peak queue depth, and whether the final file plays |

Compare Release builds on the same Windows machine with identical inputs. Record hardware, OS, displays, sampling tools, sample size, and reproduction steps. Mark unimplemented paths as untested. Optimize measured hot spots. Justify allocator changes, CPU specialization, and new parallelism frameworks with separate compatibility and performance evidence.

The current playback worker exposes three session-local counters with each delivery. `submitted_frames` counts frames that reached the bounded handoff, `delivered_frames` counts frames returned to the UI, and `dropped_frames` counts pending frames replaced by a newer due frame. These counters describe queue coalescing. They do not measure display scanout, decoder rejection, frames skipped before a seek target, audio drift or long-run cadence. A video presenter failure adds one bounded RGBA8 recovery buffer and retains one most-recent YUV frame for conversion. Measure that peak separately from the normal SDL surface before enabling a future accelerated backend.

## Still image codec comparison

Windows 11 build 26300, AMD Ryzen 7 8845HS, 1920 × 1080 desktop, 976 × 688 physical window including borders, Rust 1.100.0 x64 MSVC and CPUI 0.4.3. Build with `cargo build --workspace --release --locked`. Start in the tray and forward opens in the order shown. Use the same local 16:9 System.Drawing files with a midnight-blue background and an orange-red ellipse. Sample resident process private bytes with PowerShell about every 8 ms after the secondary launch returns, record at 1.45 seconds from launch and wait one more second before continuing.

| Scenario | Previous Windows codec build | Built-in Rust codecs |
| --- | ---: | ---: |
| Tray before opening | 4.3 MiB | 4.4 MiB |
| 960 × 540 JPEG | 9.1 MiB | 10.7 MiB |
| 3840 × 2160 JPEG | 40.8 MiB | 33.1 MiB |
| 7680 × 4320 JPEG | 135.9 MiB | 104.4 MiB |
| 7680 × 4320 RGBA PNG | 135.9 MiB | 136.3 MiB |
| Largest observed peak switching between the 8K PNG and JPEG | 265.4 MiB | 231.7 MiB |
| After returning to the small JPEG and closing the viewer | 4.8 MiB | 5.7 MiB |

A separate run opened the same 8K JPEG, waited for editing to become available and activated the percentage button to switch from fit to 100%. Private memory at 100% was 229.4 MiB with an intermediate full-size RGBA display copy and 110.1 MiB after limiting conversion to the visible region plus a pan margin. The full RGB source remains resident. These are individual samples. Short peaks, GPU memory, system clipboard copies and display latency are outside this measurement. The 8K JPEG saves about 31.6 MiB in decoded storage by using three channels. The RGBA PNG still needs all four.

The separate [offscreen probe](../cpui.md#image-viewer) measured median zoom and pan frame times of 3.06 ms and 3.01 ms at 4K and 3.41 ms and 2.98 ms at 8K in one Release run. It used 96 frames per action with synthetic RGBA8 input. It excludes decoding and background display conversion.

## Image viewer measurements

Windows 11 build 26300, AMD Ryzen 9 9950X, x64 MSVC, Rust 1.101.0, CPUI 0.4.3, Release. Run the [zoom probe](../cpui.md#image-viewer) three times. Each run measures 96 frames per opaque source in a 1920 × 1080 offscreen window at scale 1. The ranges below cover the three runs. The alpha scan runs once per decoded image, outside the frame timer.

| Viewer build | Source | Median frame | P95 frame | Alpha scan |
| --- | --- | --- | --- | --- |
| Floating toolbar | 3840 × 2160 | 2.25–2.46 ms | 2.71–4.07 ms | 1.66–2.68 ms |
| Floating toolbar | 7680 × 4320 | 2.74–3.61 ms | 3.43–6.49 ms | 6.69–7.30 ms |
| Folder navigation and rotation | 3840 × 2160 | 4.12–5.57 ms | 6.18–9.05 ms | 2.19–4.37 ms |
| Folder navigation and rotation | 7680 × 4320 | 5.21–7.13 ms | 7.59–10.30 ms | 10.73–17.10 ms |

The later run took longer even for the separate alpha scan. An alternating 4K check produced median times of 4.93 and 4.91 ms with the navigation buttons, and 4.95 and 4.36 ms without them. The cause of the increase across builds remains unresolved. Compare both binaries under the same system load before attributing it to a specific change.

For the folder navigation build, opening a 3840 × 2160 PNG, pressing Right, Ctrl+R and Left switched to a 7680 × 4320 PNG, displayed it at 4320 × 7680 and returned to the first file. Both files retained their original SHA-256 hashes. The clipboard tests use synthetic images in the CPUI offscreen host. They do not measure Windows clipboard latency.

In a single run before the floating toolbar, the same probe measured median frame times of 2.40 ms and 2.88 ms respectively. Drawing the checkerboard behind every image raised those medians to 3.53 ms and 3.46 ms in one run. The viewer now skips the checkerboard for verified opaque images. These results do not establish display frame rates, performance on lower-end hardware, or costs for transparent images.

For the desktop check, start the Release build in the tray, then launch it with synthetic opaque PNGs at 4K, 8K, 4K and 8K. The same 960 × 680 viewer handled all four opens. PowerShell process samples showed about 38 MiB of private memory at 4K, 133–134 MiB at 8K and up to 166 MiB during replacement. Sampling at roughly 10 ms can miss shorter peaks. After F11, Escape and closing the viewer, the resident process used 4.7 MiB, compared with 2.2 MiB before first open. Its CPU time did not increase over the next three seconds. This single sequence included accessibility inspection.

## Opacity scan and zoom settling

On the Windows configuration above, run the [probe](../cpui.md#image-viewer) on the PNG export build with the same pan measurement added, then on the information sheet and flip build. Run A/B, B/A, A/B twice. Each cell is the median of six runs. Zoom and pan report the median frame time from each run. Each source uses 96 simulated zoom frames and 96 pointer moves at 100% scale. The alpha scan runs once per source.

| Source | Alpha scan before → after | Zoom before → after | Pan before → after |
| --- | --- | --- | --- |
| 3840 × 2160 | 1.89 → 1.52 ms | 2.63 → 2.70 ms | 2.18 → 2.23 ms |
| 7680 × 4320 | 8.19 → 5.54 ms | 3.11 → 3.37 ms | 2.25 → 2.40 ms |

The block scan reduced work at load time. Median frame times increased in this sample. The 8K zoom medians ranged from 3.02 to 3.59 ms before and 2.84 to 3.82 ms after. The samples overlap and do not isolate the cause. A separate trial of `Frame::pixels` at 100% increased 8K pan medians from 1.96–2.01 to 2.50–2.57 ms over three runs. The viewer retains `Frame::pixels_scaled` at all scales.

Run `cargo test --workspace --locked --lib zoom_finishes -- --nocapture` to count animation frames through rest, including the tail beyond the timing probe. For a 1600 × 900 source in an 800 × 600 window at scale 1 and simulated 60 Hz, a 48-unit wheel step settled in 12 frames in either direction, down from 15. A 240-unit step settled in 16 frames in and 14 out, down from 17 each. The spring snaps to the exact target once all edges have less than half a physical pixel left to travel.

## Progressive folder navigation

On the Windows configuration above, use six local 8640 × 5760 JPEGs named `1.jpg` through `6.jpg` (about 14 MiB each). Draw one-pixel lime lines on black every two rows with a 425-pixel rise across the frame. Add a centered number and save with the default System.Drawing JPEG encoder. Start the Release viewer at 960 × 680, scale 1. Invoke Next through Windows UI Automation four times. For each move, measure time until the native title changes and then until Rotate left reports enabled. Poll the title with a 5 ms delay. UI Automation and process inspection add latency.

| Measurement, four individual moves | Earlier viewer | Progressive viewer |
| --- | --- | --- |
| Title update | 209–224 ms | 82–97 ms |
| Rotation available | 241–274 ms | 278–303 ms |
| Peak working set | 406 MiB | 411 MiB |

The earlier title tracked a full decode. The new title can track the preview. These timings exclude display scanout. Generating a preview adds work before editing is available. Two full RGBA frames can overlap during replacement. In a separate burst, invoking Next again as soon as each title changed took 204–239 ms per move before and 105–128 ms after. Starting at 1, the sequences `→ → → ←`, `← ← ← →`, `← →` and `←` at 25 ms intervals settled on 3, 1, 1 and 6 respectively. These timings used the build with title-bar arrows. Navigation now sits on the canvas edges.

In a capture of the first window, the green channel at x = 180 over y = 150 through 290 ranged from 53 to 204 before filtering and stayed at 128 with the former Windows codec preview. This is a synthetic aliasing check. It does not establish color profile accuracy, parity with Windows Photos, or performance on network shares. The offscreen zoom probe times the UI and omits the desktop filtering worker.

## Background task comparison

Windows 11 build 26300, Ryzen 9 9950X, Rust 1.101.0 x64 MSVC, CPUI 0.4.3. Build both versions with `cargo build --workspace --release --locked`. Start each executable in the tray and send six single-instance opens alternating between synthetic opaque 3840 × 2160 and 7680 × 4320 PNGs. Sample private bytes and the window title in PowerShell about every 10 ms until each title changes. Wait 250 ms between opens. Close the viewer, then reopen the 8K file and immediately send `--quit`.

| Build | Executable | Tray private memory | Peak sampled | After close | Launch to title change |
| --- | --- | --- | --- | --- | --- |
| Thread per operation | 4,625,408 bytes | 2.70 MiB | 165.69 MiB | 4.57 MiB | 61–98 ms |
| Tokio 1.55, one scheduler and one blocking slot | 4,707,840 bytes | 2.22 MiB | 165.97 MiB | 4.23 MiB | 49–95 ms |

Both processes exited successfully and showed no CPU time increase during separate three-second idle samples before first open and after close. These are single runs. Sampling can miss short peaks. The timings include secondary process startup and exclude display presentation. They do not establish a latency or memory improvement. The [task tests](../../crates/glint-app/src/task/tests.rs) also passed 100 consecutive Release runs with synthetic work.

## Global shortcut idle cost

Windows 11 build 26300, AMD Ryzen 7 8845HS with Radeon 780M, Rust 1.100.0 x64 MSVC and CPUI Desktop 0.4.3. A standalone Release probe ran the same background CPUI event loop with and without one registered `Alt+A`. The probe alternated three 10-second samples per mode. It did not start Glint, create a tray icon, or synthesize a key press.

| Measurement | No global shortcut | Registered `Alt+A` |
| --- | ---: | ---: |
| Private memory | 1.89–1.91 MiB | 1.95–1.96 MiB |
| Working set | 10.81–10.82 MiB | 10.91–10.93 MiB |
| Threads | 5 | 6 |
| Handles | 145 | 148 |
| CPU time reported during each 10-second sample | 0.0 s observed at 0.1 s polling | 0.0 s observed at 0.1 s polling |

The probe added one message-wait thread, three handles and about 0.05–0.07 MiB of private memory. These are three paired idle samples on one machine. They do not describe Glint's total resident cost or the active overlay, and they do not measure shortcut dispatch latency. The registered shortcut was confirmed through the registration result. The separate [desktop test](screenshot-capture.md#verification) exercises the registered shortcut while Glint is in the tray.

## Resident screenshot measurements

Windows 11 build 26300, Ryzen 7 8845HS, one 1920 × 1080 desktop at 96 DPI, Rust 1.100.0 x64 MSVC, default features, CPUI Desktop 0.4.3. Build with `cargo build --workspace --release --locked`. Launch the resident executable without arguments, wait two seconds, then take three successive 10-second idle samples. Confirm the registered shortcut in preferences after measuring. Each run measures the whole process across one launch. The smaller standalone comparison above isolates the shortcut. The first run used the initial manual selection overlay.

| Sample | Private bytes (MiB) | Working set (MiB) | Handles | GDI objects | USER objects |
| --- | ---: | ---: | ---: | ---: | ---: |
| Tray before any window | 3.05–3.14 | 12.55–12.61 | 231 | 7 | 10 |
| Frozen selection, five samples | 20.82–21.23 | 46.35–47.02 | 352–354 | 16 | 31 |
| Half a second after cancellation, five samples | 4.89–5.34 | 30.22–30.85 | 342–344 | 12 | 27 |
| Twelve seconds after the last cancellation | 5.29 | 30.84 | 342 | 12 | 26 |

Use PowerShell to refresh `System.Diagnostics.Process` and read `TotalProcessorTime`, private bytes, working set and handle count. Use `GetGuiResources` for GDI and USER counts. Processor time stayed at 0.03125 seconds for the initial 30 seconds and at 0.21875 seconds for the final 12 seconds, within the resolution of that counter. Warm process memory and handle counts remained above the initial tray level. GDI object counts returned to 12 after each close. Five cycles cannot establish long-term leak freedom.

For each cycle forward `--screenshot`, wait for the first named process window with Windows UI Automation, wait another 550 ms to sample, close the overlay through its window pattern and wait for all windows to disappear. The first launch-to-window interval was 241 ms and the next four were 150–153 ms. These timings include secondary process startup and UI Automation polling every 80 ms. They do not measure Alt+A dispatch, final scanout or peak memory. The diagnostic did not save or copy any screen pixels.

### Selection with window previews and resize handles

The same Release procedure with window detection, selection controls and the unsaved-image alert enabled produced the following samples. The five cycles opened the overlay and cancelled it without confirming a selection. The alert was not displayed. The shortcut was registered.

| Sample | Private bytes (MiB) | Working set (MiB) | Handles | GDI objects | USER objects |
| --- | ---: | ---: | ---: | ---: | ---: |
| Tray before any window | 3.05–3.16 | 12.53–12.59 | 231 | 7 | 10 |
| Frozen selection, five samples | 20.82–21.09 | 39.06–39.55 | 353–355 | 16 | 31 |
| Half a second after cancellation, five samples | 4.84–5.12 | 22.82–23.31 | 343–345 | 12 | 27 |
| Twelve seconds after the last cancellation | 5.07 | 23.30 | 343 | 12 | 26 |

Reported process CPU time stayed at 0.046875 seconds during the first 30 idle seconds and at 0.328125 seconds during the final 12. The first forwarded launch reached a named window in 212 ms. The next four took 168, 173, 167 and 161 ms. The idle readings include no measurable CPU increase at this counter's resolution. A single pair of runs cannot isolate a performance difference. Memory depends on screen resolution and the warm process retained resources above the cold tray baseline.

### Selection markup and native save dialog

Use the Release configuration, host and counters from [resident screenshot measurements](#resident-screenshot-measurements). Start a fresh instance per row. Run the [desktop selection scenario](../../e2e/scenarios.ps1) with the preferences set to English and dark and the app back in the tray. Invoke the Adjust case through `--screenshot` five times. For each capture, select the 320 × 240 color fixture, reselect, move and resize to 48 × 48. Vary the steps between resize and **Edit** as shown. Check the expected pixels in the editor and close it before repeating. The first row expects the original color in both sampled positions. No desktop pixels are saved or copied.

Take process samples 350 ms after resize, after redo in the dialog case, and after closing the viewer information sheet. Measure again 500 ms after closing the viewer and after another 12 seconds idle on the last cycle. The range covers the five post-close samples. The last four columns are final idle readings.

| Steps before Edit | Post-close private MiB | Idle private MiB | Idle working set MiB | Handles | GDI / USER |
| --- | ---: | ---: | ---: | ---: | ---: |
| No marks | 5.91–6.77 | 6.59 | 27.12 | 361 | 12 / 26 |
| Mask a corner, undo, redo | 5.92–6.89 | 6.59 | 27.10 | 361 | 12 / 26 |
| Same mark and history, open and cancel the native save dialog | 14.71–16.41 | 16.31 | 66.04 | 668 | 74 / 43 |

In the third run, adding the mask and undoing and redoing it changed sampled private memory by 0.00–0.05 MiB per cycle before opening the dialog. GDI counts after each close stayed at 74 for the dialog run and 12 in the other two runs. The higher retained resource count was associated with opening the dialog. These samples cannot identify the owner of retained allocations. Process CPU time did not advance during the final 12 idle seconds in any run. These are point samples of a small selection. They do not establish peak memory, large-image performance or long-term leak behavior.

Related rules include [`M-HOTPATH`](../references/microsoft/guidelines.md#M-HOTPATH), [`M-MEM-REUSE`](../references/microsoft/guidelines.md#M-MEM-REUSE), [`M-INITIAL-CAPACITY`](../references/microsoft/guidelines.md#M-INITIAL-CAPACITY), and [`M-LOG-OVERHEAD`](../references/microsoft/guidelines.md#M-LOG-OVERHEAD).

[Development standards](README.md) · [References](../references/README.md)
