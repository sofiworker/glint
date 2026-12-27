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

In a capture of the first window, the green channel at x = 180 over y = 150 through 290 ranged from 53 to 204 before filtering and stayed at 128 with the WIC preview. This is a synthetic aliasing check. It does not establish color profile accuracy, parity with Windows Photos, or performance on network shares. The offscreen zoom probe times the UI and omits the desktop filtering worker.

## Background task comparison

Windows 11 build 26300, Ryzen 9 9950X, Rust 1.101.0 x64 MSVC, CPUI 0.4.3. Build both versions with `cargo build --workspace --release --locked`. Start each executable in the tray and send six single-instance opens alternating between synthetic opaque 3840 × 2160 and 7680 × 4320 PNGs. Sample private bytes and the window title in PowerShell about every 10 ms until each title changes. Wait 250 ms between opens. Close the viewer, then reopen the 8K file and immediately send `--quit`.

| Build | Executable | Tray private memory | Peak sampled | After close | Launch to title change |
| --- | --- | --- | --- | --- | --- |
| Thread per operation | 4,625,408 bytes | 2.70 MiB | 165.69 MiB | 4.57 MiB | 61–98 ms |
| Tokio 1.55, one scheduler and one blocking slot | 4,707,840 bytes | 2.22 MiB | 165.97 MiB | 4.23 MiB | 49–95 ms |

Both processes exited successfully and showed no CPU time increase during separate three-second idle samples before first open and after close. These are single runs. Sampling can miss short peaks. The timings include secondary process startup and exclude display presentation. They do not establish a latency or memory improvement. The [task tests](../../crates/glint-app/src/task/tests.rs) also passed 100 consecutive Release runs with synthetic work.

Related rules include [`M-HOTPATH`](../references/microsoft/guidelines.md#M-HOTPATH), [`M-MEM-REUSE`](../references/microsoft/guidelines.md#M-MEM-REUSE), [`M-INITIAL-CAPACITY`](../references/microsoft/guidelines.md#M-INITIAL-CAPACITY), and [`M-LOG-OVERHEAD`](../references/microsoft/guidelines.md#M-LOG-OVERHEAD).

[Development standards](README.md) · [References](../references/README.md)
