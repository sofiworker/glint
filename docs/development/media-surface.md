# Media surface design

**Status — The default Windows build enables `sdl3` and integrates the SDL software surface for still images and video playback.** Images use an owned RGBA8 display cache. Video frames use a bounded OxideAV worker with Windows Media Foundation fallback, I420/NV12 upload, timestamp pacing, pause, resume, replay, one-second seeking, full-screen, cancellation, session-local handoff counters and a renderer-independent CPU recovery raster. CPUI still owns the host window, controls and accessibility. Direct native external-layer composition, YUV color metadata, audio, frame-rate metrics, device promotion and device-loss recovery remain open.

Separate [Windows decoder probes](media-plugins.md#video-decoder-provider-feasibility) exercised SDL 3.4.22 with real video. The integrated Release matrix now presented 60 frames from all 12 local samples, with OxideAV handling 11 and Media Foundation handling WMV2. 10-bit VP9 is reduced to 8-bit SDR only after explicit sample validation. zvidlib remains disabled after its hardware-preferred teardown crash.

[TODO](#active-todo-list) · [Implementation](#current-software-path) · [Presenter probe](#presenter-feasibility-check) · [Boundary](#ownership) · [Interface](#surface-contract) · [Pixels](#preparing-a-view) · [Controls](#cpui-composition-and-input) · [Fallback](#backend-selection-and-recovery) · [Evidence](#prototype-evidence) · [Delivery](#delivery-and-acceptance)

## Active TODO list

Keep this checklist as the status source for the rendering work. A checked prototype item is evidence for that isolated experiment only. It does not mean the capability is integrated in Glint.

### Implementation sequence

SDL presents media, CPUI owns the host window and controls, and the application owns backend selection and recovery.

- [x] **Stage 0 — Freeze the boundary.** Keep image decoding and editing in `glint-media`, native presentation in `glint-platform`, and scheduling in `glint-app`. Do not add Gray8/RGB8 drawing APIs to CPUI.
- [x] **Stage 1 — Media frame contract.** `glint-media` now exposes a borrowed, packed `FrameView` with dimensions, layout, bytes and stride. `PixelFrame::from_packed` validates dimensions and buffer lengths at construction. Gray8, RGB8 and RGBA8 are covered first, while alpha and high-bit-depth layouts remain explicit for later presenter work.
- [x] **Stage 2 — SDL CPU presenter.** `glint-platform::SdlPresenter` draws Gray8, RGB8 and RGBA8 on a reusable offscreen surface. It creates no SDL window. Unsupported packed layouts return `Unsupported`.
- [x] **Stage 3a — MediaSurface submission.** The application submits prepared image views on the owner thread. A renderer failure disables the presenter until the viewer closes.
- [x] **Stage 3a.1 — Generation gate.** Validate the source, requested region and prepared frame before SDL submission. Late frames are discarded before either the native presenter or the CPUI painter can observe them. A backend failure is recorded only for the current view, so an old request cannot disable a new viewer session.
- [x] **Stage 3a.2 — Visible CPU bridge.** Cache the SDL output for JPEG previews, filtered views and native-resolution regions. Upload native Gray8, RGB8 and RGBA8 directly. Preserve straight alpha and compare the composed image and controls against the fallback in [offscreen tests](testing.md#sdl3-software-trial).
- [x] **Stage 3b — Same-window CPU composition.** SDL presents into a software surface owned by `MediaSurface`. CPUI borrows video RGBA rows synchronously during `App::paint`, then draws controls in the same window. Still-image readback remains an owned cache because its worker result is reused by image interactions. A general native external-layer API is still separate.
- [ ] **Stage 4 — Native-layer desktop acceptance.** If CPUI accepts an external media layer, verify its pointer capture, keyboard focus, accessibility, DPI, full-screen, minimize/restore and teardown on the Windows desktop. The current SDL software path already has same-window keyboard and lifecycle coverage.
- [ ] **Stage 5 — Renderer policy.** Add CPU → integrated GPU → discrete GPU selection only after the CPU presenter and composition contract pass. Verify the actual device, device loss and return to CPU. Keep automatic promotion disabled until measurements justify it.
- [x] **Stage 6a — Timed video baseline.** Feed validated I420 and NV12 frames through SDL with a bounded latest-frame slot, timestamps, cancellation, pause/resume, replay and decoder fallback. Audio, frame-rate metrics and long-run synchronization remain open.
- [x] **Stage 6b — Seek baseline.** Restart the current decoder session at the nearest usable keyframe, discard frames before the requested position, preserve paused playback with one presentable frame and keep the OxideAV to Media Foundation fallback in the same worker. The toolbar exposes one-second backward and forward actions.
- [x] **Stage 6c — Handoff accounting baseline.** Report session-local submitted, delivered and coalesced frame counters with each worker delivery. Coalesced frames are those replaced before UI consumption. Decoder rejects and seek-target discards remain separate outcomes. Full cadence, audio drift and long-run reporting remain open.

### Prototype evidence and remaining checks

- [x] **CPU image proof.** Decode synthetic Gray8 and RGB8 PNGs with `glint-media`, draw them through an SDL software renderer attached to a CPUI-owned child window, and verify resize, full-screen and teardown. Tab followed by Enter activated the overlapped CPUI control. A coordinate mouse click at that hidden control did not reach it because the opaque child covered the hit area.
- [x] **Separate-window overlay diagnostic.** Verify desktop alpha composition, pointer and keyboard activation, resize and full-screen behavior with a second CPUI window. The fresh rerun showed the RGB image beneath the transparent overlay and accepted both a coordinate mouse click and Enter. Closing the SDL child removed the overlay and restored CPUI painting. Earlier study evidence covers minimize and restore. Keep this diagnostic separate from the viewer architecture because it is not a same-window composition contract.
- [x] **Same-window CPUI composition.** Verify the SDL media region and CPUI controls are painted in one window. The desktop suite covers keyboard activation, full-screen, close, reopen and image/video switching. Physical mouse, screen-reader, DPI and minimize/restore coverage remain open.
- [x] **SDL adapter-selection research.** Check the pinned SDL source and create devices using both power-preference values. The SDL 3.4.22 D3D11 renderer opened DXGI adapter zero, and the actual device resolved to the Radeon 780M. The D3D12 GPU API returned the same adapter name with both preference values and exposes no adapter-LUID selector. This completes the SDL capability check, not Glint's CPU → integrated → discrete policy.
- [x] **Production CPU-first fallback.** Still-image presenter failures retain the reference raster. Video presenter creation, upload and paint failures disable SDL for the current window, convert the last validated I420/NV12 frame to a bounded RGBA8 CPU raster and keep CPUI painting the same view. Unit tests cover the disabled-presenter path and padded YUV rows. Device loss, unsupported decoder layouts and the desktop fault-injection run remain open.
- [ ] **YUV color metadata.** Carry the decoder's matrix, range, primaries and transfer function with each frame. Configure SDL and the CPU converter from the same metadata, then validate BT.601, BT.709 and HDR cases against reference samples. The current recovery conversion uses BT.601 limited range to match SDL's present default. Clips that declare other color spaces still need explicit validation.
- [ ] **Hybrid GPU selection.** Keep GPU promotion disabled until the production CPU presenter is integrated and a native backend can select and verify an adapter by LUID. Test integrated-only, discrete-only and hybrid systems, then prove return to CPU. The current machine has no discrete adapter to test.
- [x] **Decoder and system-fallback feasibility.** Test [OxideAV](media-plugins.md#video-decoder-provider-feasibility) first and Windows Media Foundation as the system decoder fallback. Ordered probes confirmed OxideAV success skips fallback for H.264, while its WMV2 rejection is followed by successful Media Foundation NV12 presentation. The integrated worker performs the handoff in one process before the first frame is delivered. Keep unsupported formats and local codec availability explicit.
- [x] **zvidlib pure-Rust format matrix.** Run the same 12 samples with zvidlib 0.5.1026 and `HardwarePreference::Avoid`. Eight cases decoded at least 60 frames and were presented as RGBA8 through SDL's software renderer. The AVI/MPEG-4, MKV/FFV1, WMV2 and Ogg/Theora cases were unsupported. The [decoder matrix and teardown evidence](media-plugins.md#video-decoder-provider-feasibility) record the exact result.
- [ ] **zvidlib native-backend teardown.** `Prefer` and `Require` both decode five H.264 frames then fail on reader release with `0xc0000005` in a probe without SDL. Identify the accepted backend and reduce the teardown failure before enabling a native backend. Keep `Avoid` as the tested zvidlib setting.
- [x] **Same-session decoder fallback.** Run OxideAV first and Media Foundation in the same Glint video worker when the pure-Rust provider returns unsupported before delivering a frame. The format matrix covers WMV2, MPEG-4 AVI and 10-bit VP9 handling. Installed Windows codec availability remains machine-dependent.
- [ ] **Playback-engine comparison.** Compare a playback engine such as alhazen-core separately for SDL frame delivery and backend policy before changing the current OxideAV baseline.
- [x] **Production video baseline.** Integrate the selected decoder provider, bounded timestamp scheduler and viewer controls. The current baseline is video-only and local-file playback. Audio synchronization, full frame-rate reporting and native device recovery are follow-up work.

## Decision

Use [SDL3](https://wiki.libsdl.org/SDL3/README-platforms) as the shared presenter for prepared image and video frames. Keep one viewport and composition policy for still images, animation and timed video. CPUI owns the window, controls, input and accessibility. Glint owns the CPU-first policy, optional GPU promotion, actual-device verification and recovery. Keep the existing CPUI painter available during integration and recovery. The video decoder prototypes use OxideAV first and Windows Media Foundation for unsupported capabilities. Same-process provider fallback is now covered by the worker and format-matrix tests.

Give each viewer window one `MediaSurface` that displays the current view and its controls. Start on the CPU. For sustained work that misses its presentation budget, try a verified integrated GPU first and a discrete GPU last. Keep a CPU path available throughout the session. An idle photograph needs no device selection, upload or recurring render timer.

Keep `image`, the reduced JPEG preview path and `moxcms` in the [image pipeline](image-pipeline.md). They supply orientation, color handling, source precision and bounded decoding. A video provider supplies timed CPU planes or a native texture lease. SDL receives validated frames and does not replace either provider. The system decoder fallback is separate from renderer recovery and CPUI's paint fallback. Leave SDL3_image out of the initial dependency set. A CPUI pixel-format change is unnecessary for the presenter. Treat general external-layer integration as a separate upstream topic.

### Current software path

The [application coordinator](../../crates/glint-app/src/surface.rs) owns the latest display request. The default Windows build creates the [SDL software presenter](../../crates/glint-platform/src/sdl_presenter.rs) on the first submission. Still images use an owned output cache. Video keeps a reusable SDL target and borrows its flushed RGBA rows only for the synchronous CPUI paint callback. A size change replaces the target only after allocation succeeds. Closing the viewer cancels pending delivery, releases the target and resets the backend for the next window.

| Input | Route to SDL |
| --- | --- |
| Native Gray8, RGB8 or RGBA8 | The [viewer](../../crates/glint-ui/src/viewer/raster.rs) requests the visible region plus a pan margin once layout settles. The presenter uploads RGB24 or RGBA32 from the borrowed rows at the source stride. Gray8 uses a mutable copy of the region and a neutral 256-entry INDEX8 palette. |
| Downscaled or high-precision view | The [worker](../../crates/glint-app/src/loader/resize.rs) filters at the requested resolution. Before submitting RGBA8, the application checks the active source, grid, region and result dimensions. Loading a replacement invalidates pending work. |
| Progressive JPEG preview | The [desktop](../../crates/glint-app/src/desktop.rs) passes the current preview through the same presenter before handing it to the viewer. The editable source and export continue to use the full decode. Video frames are delivered by the separate bounded playback worker. |

SDL copies each texture with no texture blending so straight RGBA colors, including alpha-zero colors, survive. Still-image rendering writes an independent RGBA8 display view. Video rendering keeps the SDL software surface alive and borrows tightly packed rows only while CPUI paints the media custom area. If SDL cannot create, upload or expose its software target, `VideoFrame::to_rgba8` converts the same validated I420/NV12 frame with SDL-compatible BT.601 limited-range math. `MediaSurface` retains one most-recent YUV frame only for paint-time recovery, switches the current window to `Presenter::Disabled`, and paints the owned RGBA8 result through the existing CPUI callback. CPUI then draws the checkerboard, crop guides and controls in the same host window. Never use the display view as an editable source.

An unsupported layout leaves the presenter eligible. Other presenter errors retain a filtered view or send the native region to the fallback worker. The worker can use the [SDL surface blitter](../../crates/glint-platform/src/surface.rs) for native opaque Gray8 or RGB8 independently of the renderer. A failed blit retries the same job with the reference filter and disables the blitter for this window. Default builds use the reference filter and can paint RGBA8 directly.

The Windows trial statically links [sdl3](https://docs.rs/sdl3/0.24.0/sdl3/) and SDL from the [locked dependency graph](../../Cargo.lock). The binding uses MIT and SDL uses the zlib license. The feature leaves the image, mixer and font add-ons disabled. The default Windows build enables SDL and the `--no-default-features` configuration is retained for the image-only reference path. Review bundled source notices and [packaging](../../release/README.md) before distributing a feature-enabled build.

#### Viewer verification

Windows 11 build 26300, Ryzen 7 8845HS, 1920 × 1080 desktop, Rust 1.100.0 x64 MSVC, CPUI 0.4.3 and SDL 3.4.22. Run the [local checks](testing.md#local-verification) and the [SDL feature checks](testing.md#sdl3-software-trial) sequentially.

| Build | Workspace tests | Windows desktop scenarios |
| --- | --- | --- |
| Default debug (SDL3) | 86 passed, two timing probes ignored | Image and video scenarios passed |
| Image-only debug (`--no-default-features`) | 77 passed, one timing probe ignored | Image scenarios passed |
| Default Release (SDL3) | Release build passed | Image and video scenarios passed |
| Image-only Release (`--no-default-features`) | Release build passed | Image scenarios passed |

The [full-screen scenario](../../e2e/scenarios.ps1) used Windows UI Automation to zoom and refit a semi-transparent image. The saved PNG retained its 1920 × 1080 dimensions and center alpha of 128. The source bytes remained unchanged. A debug run exposed the idle timer expiring during accessibility activation. The toolbar now renews that timer on zoom changes and full-screen button activation. The offscreen regression test also pauses after keyboard focus before using Enter or Space. Physical pointer input, display scanout and native external layers remain outside these checks.

The separately run [4K and 8K timing probe](../cpui.md#image-viewer) passed in Release. It measures the offscreen UI without the application presenter. The SDL bridge's upload and end-to-end latency remain unmeasured. Video timing is correctness-tested but lacks a long-run cadence benchmark.

### Presenter feasibility check

An isolated C++ probe on Windows 11 x64 used one SDL 3.4.22 renderer at a time. It created a texture from a prepared still-image surface, then reused a streaming texture for four RGBA8 frames and three neutral-chroma NV12 frames. Software and D3D11 both passed readback before presentation. The NV12 samples produced monotonic grayscale output for Y values 64, 128 and 192. This validates the common presenter boundary for still content and prepared timed frames. It does not validate a decoder, playback clock, audio, frame dropping, CPUI composition, or a native texture lease from a decoder.

| SDL renderer | Still image texture | RGBA8 frame sequence | NV12 frame sequence |
| --- | --- | --- | --- |
| Software | Pass | 4 frames pass | 3 frames pass |
| D3D11 | Pass | 4 frames pass | 3 frames pass |

### Native-resolution display comparison

A Windows 11 x64 Release probe on a Ryzen 7 8845HS compared [the reference filter](../../crates/glint-media/src/display.rs) and [SDL software drawing](../../crates/glint-platform/src/surface.rs) using Rust 1.100.0 and SDL 3.4.22. All displayed bytes matched. Keep the reference path as the default while SDL takes longer for these regions. The probe excludes decode, CPUI composition, display latency and GPU work.

Decode synthetic Gray8 and RGB8 PNGs at both resolutions below. Request a 1441 × 811 region at source resolution, alternating which implementation runs first. Move the region horizontally by five pixels across eleven positions. Time allocation and drawing, then compare every pixel outside the timer. Run four warmups and forty measured pairs per case. Repeat in three processes. The table reports the median of the three per-run medians and the median of the three nearest-rank p95 values in milliseconds.

| Source | Reference median | SDL median | Reference p95 | SDL p95 |
| --- | ---: | ---: | ---: | ---: |
| Gray8 3840 × 2160 | 1.328 | 2.281 | 1.500 | 2.573 |
| Gray8 7680 × 4320 | 1.287 | 2.062 | 1.451 | 2.797 |
| RGB8 3840 × 2160 | 1.678 | 4.007 | 1.975 | 4.746 |
| RGB8 7680 × 4320 | 1.723 | 3.859 | 2.139 | 4.766 |

Both methods use the same decoded source, grid and 1441 × 811 region, allocate one RGBA8 view and return identical bytes. The table measures pixel conversion only. Across the three runs, the 8K Gray8 median is 2.062 ms with SDL and 1.287 ms with the reference. The 8K RGB8 median is 3.859 ms with SDL and 1.723 ms with the reference. This does not measure a native SDL window, GPU presentation or end-to-end interaction.

### Release memory comparison

A separate staged Release probe ran three processes per packed format and conversion path on Windows 11 x64. It generated a synthetic 7680 × 4320 PNG, decoded it with `glint-media`, and sampled private bytes and peak paged memory at named stages. The current-view case drew a 1441 × 811 crop and repeated 120 horizontal pans between eleven positions. A second crop stayed live during replacement. The full-view control allocated a 7680 × 4320 RGBA8 frame. Values are medians across the three process runs, in MiB.

| 8K input | Decoded source | One retained crop after 120 pans | Two crops overlap during replacement | Full-size RGBA8 view |
| --- | ---: | ---: | ---: | ---: |
| Gray8 | 33.98 | 38.46 | 42.95 peak paged | 160.80 |
| RGB8 | 97.45 | 101.92 | 106.45 peak paged | 224.27 |

The reference and SDL software converters both returned to the decoded-source value after the views were released. A full-size RGBA8 frame added about 126.56 MiB over the decoded source, compared with about 4.46 MiB for the retained visible crop. These are staged process measurements, not GPU or desktop-compositor accounting. They support bounded visible-region storage but do not establish display latency or playback performance.

### Platform integration

SDL can [wrap native windows and views](https://wiki.libsdl.org/SDL3/SDL_CreateWindowWithProperties). Isolate attachment to CPUI, handle lifetimes, display scaling and device identification in platform modules. The Windows implementation can use the existing [`windows` bindings](../../crates/glint-platform/Cargo.toml) to inspect the device SDL created. A separate Direct3D presenter would require Glint to manage its own swap chain, resize handling and device resources. Revisit it only for a demonstrated gap in SDL.

| Target | Native integration | Validation status |
| --- | --- | --- |
| Windows | Use the CPU SDL surface while qualifying native external composition. Verify future hardware adapters through DXGI and DXCore. | The default build integrates software-rendered image views and timed video with CPUI in one host window. The [separate native-window probes](#prototype-evidence) cover SDL child attachment, input limitations and a diagnostic overlay. Native external layers and device recovery remain open. |
| macOS | Verify attachment to a Cocoa window or view and the lifetime of the borrowed view. | Planned. Return unsupported for native presentation. |
| Linux | Verify X11 window and Wayland surface ownership separately, including the Wayland surface role. | Planned. Return unsupported for native presentation. |

Enable each target only after checking CPUI input and overlay composition, scale changes, teardown and CPU recovery on that target. Keep the [platform support status](platform.md) independent of SDL's platform list.

## Ownership

| Owner | Responsibility |
| --- | --- |
| [glint-core](../../crates/glint-core/src/image.rs) | Define source geometry and edit coordinates. Keep native handles and CPUI types outside the domain. |
| [glint-media](../../crates/glint-media/src/lib.rs) | Own decoded samples, color interpretation, filtering and source-quality edits and output. Provide a checked, read-only view of prepared pixels. |
| [glint-ui](../../crates/glint-ui/src/viewer.rs) | Own viewport, crop selection, focus, localized controls, theme and motion. Derive placement and hit testing from one layout. Retain the existing CPUI paint path. |
| [glint-app](../../crates/glint-app/src/desktop.rs) | Own the per-window surface, backend policy, work scheduling, reservations and current revision. Connect UI and platform through safe calls. |
| [glint-platform](../../crates/glint-platform/src/lib.rs) | Own the shared SDL presenter and its resources behind a safe interface. Isolate native window attachment, adapter discovery and thread-affine cleanup for each target. |

Keep these responsibilities in the five existing crates. The surface can discard every display resource without losing the original, an unsaved paste, an edit or a confirmed export. Today the viewer holds the shared source frame. The future [document model](image-pipeline.md#document-and-frame-ownership) can supply the same views without keeping a full decode resident.

## Surface contract

The following names describe an internal design in `glint-app`. The coordinator returns paint work to the existing CPUI callback or passes validated layers to a platform presenter. Only the platform adapter needs a scoped window binding. A native handle must never enter a worker request or outlive its owner.

| Operation | Inputs and result |
| --- | --- |
| `attach` | Bind a new window generation and select the CPU path. Initialize native resources lazily after a valid layout. A failed optional attachment leaves CPUI usable. |
| `configure` | Accept a viewport revision, signed physical origin, clipped extent and scale. Identical layouts are idempotent. Suspend on a minimized or empty canvas before constructing a nonzero `PixelSize`. |
| `submit` | Accept a revisioned, immutable view with coverage and quality. Replace pending display work only after validation. Return accepted, stale or a classified error. Submission does not imply presentation. |
| `present` | Use the latest compatible view, placement, overlay revision and damage. Return presented, unchanged, suspended or a typed failure. A successful draw acknowledges only the revisions actually drawn. |
| `detach` | Invalidate the window generation, stop delivery and release native resources on the owner thread before the parent is destroyed. Repeated detach is safe. |

Separate three kinds of identity.

- **Content** includes the window generation, source identity, edit revision, decode settings, quality, source coverage, sample grid and color interpretation. Initially use the [shared source allocation and requested region](../../crates/glint-ui/src/viewer/raster.rs) together with generation and revision checks.
- **Placement** includes the requested view generation, physical canvas, clip, zoom, pan and DPI. Ignore late completions for superseded requests, including equal-sized pans to different origins. Reuse accepted pixels only if their coverage, sampling grid and quality still satisfy the new view.
- **Presentation** includes the backend generation and overlay revision. Invalidate device resources on a switch. A toolbar fade changes only the overlay. Window exposure can require a new present even with identical content.

For example, after opening image B while a detailed region of A is pending, a late result from A cannot replace B. A resize of B can reuse its overview while a matching region is prepared. If the device disappears during that resize, the new CPU surface draws B at the latest placement. Navigation and source-quality operations remain under the [document commit rules](image-pipeline.md#from-user-action-to-pixels).

## Preparing a view

1. Derive the canvas in logical CPUI units. Convert its origin and extent to physical pixels separately using [the viewer placement rules](../../crates/glint-ui/src/viewer/raster.rs). Clip signed coordinates before indexing. Invert the same transform for pointer input. Keep crop bounds half-open in oriented source pixels.
2. Request the smallest adequate fit or visible region, with a bounded pan margin and filter footprint. The current [resize worker](../../crates/glint-app/src/loader/resize.rs) filters decoded pixels. Region decoding from a file remains a provider capability. A full-only codec may still incur a full decode.
3. Prepare the view under the [color and precision contract](image-pipeline.md#color-and-precision). Apply orientation and the supported color transform once. Retain the existing high-quality, alpha-weighted filter for settled downscales. Use a cheaper temporary sample during interaction only if a final filtered result follows.
4. Present the view under the controls. Copy and export always use the captured source and edit revision. Exclude toolbar pixels, crop guides, display mattes and low-resolution previews from saved output.

| Prepared input | Current CPU view conversion | Hardware considerations |
| --- | --- | --- |
| Opaque Gray8 in display space | The default Windows SDL path uses a neutral 256-entry INDEX8 palette and returns an RGBA8 view. | A verified single-channel texture could preserve one byte per sample. Check the actual format and gray mapping. |
| Opaque RGB8 in display space | The presenter uploads the selected RGB24 rows and returns an RGBA8 view. | Budget four bytes per pixel when the driver expands the texture. Limit uploads to the prepared view. |
| Straight sRGB RGBA8 | Upload straight alpha with blending disabled. Let the final compositor apply alpha once. | Specify channel order and blend mode explicitly. Test transparent edges over both themes. |
| Gray plus alpha, 16-bit samples or a required color conversion | Use [display_region](../../crates/glint-media/src/display.rs) or an equivalent worker conversion at the requested size. Preserve editing precision. | Upload the converted view until equivalent native output is demonstrated. |
| Unsupported layout or filter | Use the reference CPU raster. Reject invalid buffers before trying a backend. | A format accepted by an API does not guarantee native storage or equal filtering. |

For the first implementation accept top-down, positive-stride packed buffers only. Validate layout, nonzero dimensions, checked row size, stride, accessible last row and native integer ranges before creating a surface. Follow [buffer safety](safety.md#image-and-video-buffers). A borrowed SDL wrapper must be destroyed before its storage is released. Never let native code mutate shared source pixels. If a safe immutable borrow cannot be guaranteed, copy only the bounded view into owned storage.

Use the existing [latest-request policy](concurrency.md#resident-image-tasks) for disposable work. Allow one active and one replaceable pending filter request, with one latest result for delivery. Cancel obsolete work between rows or stages. Publish before waking CPUI. Keep heavy conversion and resampling off the UI thread. No lock may span a native call or callback.

Reserve CPU and device storage before allocation. Include the previous view, incoming view, overlay, scratch space, staging buffers and overlapping presenters during a switch. Count shared buffers once. Evict reproducible data first. If both presenters cannot fit, retain a bounded CPU view, release the old device resources and then try the candidate. Preserve the existing per-file and per-frame limits. A budget rejection must not silently reduce export quality.

## CPUI composition and input

CPUI owns the event loop and the top-level window. The current fallback uses the existing `custom_area` and `App::paint`. A separate Windows probe wraps a non-activating child HWND with SDL software drawing. The child follows resize and full-screen layout. Tab + Enter activated the parent CPUI control while the child remained attached. In a fresh run, a coordinate mouse click at the covered toolbar position did not activate it. An earlier click observation was not reproducible. The captured frame showed the child covering the toolbar, so the overlapping control was not visually or pointer accessible. Every overlay intersecting that child must participate in the same composition or the viewer must use the CPUI fallback.

A second probe placed a transparent, always-on-top CPUI window over the SDL child. The first version covered the whole parent and stayed at its old screen rectangle during full screen, so it also intercepted unrelated parent controls. The follow-up kept both windows in one CPUI process, clipped the overlay to the media rectangle, recomputed screen-space bounds and requested a short repaint interval. A fresh run showed the RGB media through the overlay and accepted a coordinate pointer click and `Enter`. It followed resize, full-screen entry and exit, and F11 restoration. Earlier study evidence reports minimize and restore alignment, which was not repeated in the fresh run. This demonstrates desktop alpha composition and an application-owned synchronization workaround. It still does not demonstrate same-window alpha composition or a CPUI external-layer contract. Keep it as a diagnostic experiment rather than the viewer architecture.

An additional renderer probe now verifies that a static image texture and successive RGBA8 and NV12 textures use the same SDL renderer on both software and D3D11. It reads back representative pixels and calls `SDL_RenderPresent`. This does not close the CPUI composition gap. The external-layer request remains about composing the presenter beneath CPUI controls and sharing one host window's layout, input and accessibility.

### External layer integration

CPUI 0.4.3 already exposes a [borrowed native window and display connection](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui/src/window.rs#L669-L698) through `Ui`. This is enough to identify the parent on Windows. It does not provide the pixels, stacking order or input behavior of controls that overlap a native child. A hole cut around a translucent toolbar exposes the parent background where the media should show through.

Prioritize a general external layer in any CPUI proposal. A minimal example should place an animated test pattern behind a fading CPUI button. The host should publish the final clipped physical rectangle, scale and visibility after layout, keep keyboard focus and accessibility in the parent, and notify the presenter before the parent closes. Support either host composition of the external layer below CPUI controls or a transparent CPUI overlay that the presenter can blend. Unsupported hosts must retain the existing paint callback.

The copy-ready request and acceptance checklist are in the [CPUI external media layer proposal](cpui-external-media-layer.md). It deliberately leaves pixel formats, decoder choices and GPU policy with the application.

Glint owns decoding, pixel meaning, backend choice and recovery. The direct layer should present prepared still or timed frames independently of CPUI's packed-pixel API. SDL or the graphics driver may still expand samples, convert color or upload a texture. Measure those costs separately. The current [software bridge](#current-software-path) supplies RGBA8 to CPUI.

### Layer order and input

| Layer, back to front | Rule |
| --- | --- |
| Background and media | Use the active theme, content placement and canvas clip. Keep the last compatible media view available independently of overlays. |
| Crop mask, guides and selection | Derive geometry from the same transform as the content. Clip to the canvas. |
| Navigation, toolbar and transient controls | Render CPUI into a transparent layer. Blend premultiplied color as `out = overlay + background × (1 − alpha)`. Validate the native byte order. Apply opacity once. |
| Popovers and modal sheets | Preserve CPUI stacking, focus trapping and dismissal. Return to CPUI painting before showing a control the native presenter cannot composite correctly. |

Route input from the parent once. Modal content takes precedence, followed by popup controls, visible toolbar and navigation, crop handles and canvas gestures. Maintain pointer capture through release or cancellation. Hidden controls must stop intercepting clicks. Preserve Tab order, Enter and Space activation, Escape behavior, localized accessible names and focus on backend changes. A separate offscreen context needs an explicit connection to the host accessibility tree. Keep native presentation experimental until parity is demonstrated.

Use the [existing motion behavior](../cpui.md#image-viewer), including reduced motion. Invalidate the union of old and new overlay bounds when controls move or disappear. Recompose over clean media pixels to avoid accumulating translucent paint. Reuse cached media when only controls change. Stop animation wakeups at rest. Repeated layout passes must never allocate a device, execute a command twice or present a partial layout.

## Backend selection and recovery

The proposed Windows order is **CPU → integrated GPU → discrete GPU**. Both current builds use CPU presentation. The following table also specifies recovery for future hardware paths. Avoid allocating a full-image software texture for a fitted preview.

| Event | Action |
| --- | --- |
| Open, fit or idle | Keep CPU presentation. An isolated slow decode, a large source or the presence of a GPU cannot trigger promotion. |
| Repeated missed presentation deadlines during interaction or playback | Measure rendering separately from decode. Try a compatible integrated device within budget. Consider a discrete device only when the integrated tier is missing, incompatible or demonstrably inadequate. |
| Candidate fails before first successful draw | Retain the working presenter. Record the failure and try the next eligible tier at most once per selection attempt. Never replace a working view with an uninitialized surface. |
| Active device lost, reset or removed | Invalidate its generation immediately, stop submissions and restore the CPU view at the same zoom, pan and crop. Resume acceleration only after a fresh capability check and a new trigger. |
| SDL unavailable, composition incompatible or CPU presentation fails | Restore native window state and the CPUI path. If that also fails, preserve the document, surface a localized recoverable error and offer retry. |
| Hidden, minimized or zero-sized | Suspend uploads and presentation. Reconfigure on restore and redraw once. |
| Close or quit | Follow the existing confirmed-save policy. Cancel disposable work, reject late events, unregister callbacks and retire outstanding reads before freeing resources. Destroy textures, renderer, SDL wrapper and owned child in that order. Release only the SDL initialization owned by this integration. |

**Initial switching policy.** Exercise acceleration through test controls only. Before enabling automatic selection, measure frame deadlines, the number of consecutive misses, the recovery interval and the minimum time between switches on representative hardware. Require a sustained improvement after setup and upload costs. Retain a successful backend during a gesture and avoid repeated retries on every frame. Clear failed-device exclusions on a relevant topology change or explicit retry. Keep cancellation, resource exhaustion, invalid input and device failure distinct. Apply [privacy rules](error-handling.md#recoverable-failures) to diagnostics.

### Windows adapter identity

Enumerate rendering candidates separately from display outputs. Check hardware capability and the required render API, texture limits and formats. Match the **actual created device** by [adapter LUID and DXCore properties](https://learn.microsoft.com/en-us/windows/win32/api/dxcore_interface/ne-dxcore_interface-dxcoreadapterproperty). Resolve ambiguous display paths with [DisplayConfigGetDeviceInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-displayconfiggetdeviceinfo). Refresh after device or topology changes. LUIDs are session-local.

Exclude software adapters and display-only virtual devices from the hardware tiers. Keep virtual monitors valid as presentation destinations. An unknown classification cannot qualify a device as discrete. A name, PCI vendor and device pair, enumeration index or low-power hint alone cannot enforce the order.

The [SDL 3.4.22 D3D11 renderer](https://github.com/libsdl-org/SDL/blob/release-3.4.22/src/render/direct3d11/SDL_render_d3d11.c#L642-L673) opens adapter zero. A fresh probe read the actual [D3D11 renderer device](https://github.com/libsdl-org/SDL/blob/release-3.4.22/include/SDL3/SDL_render.h#L506-L513), queried its adapter, and matched its LUID to DXGI enumeration index zero. The selected adapter was AMD Radeon 780M Graphics.

The [SDL GPU creation properties](https://github.com/libsdl-org/SDL/blob/release-3.4.22/include/SDL3/SDL_gpu.h#L2266-L2396) select a GPU driver and offer a low-power preference, but do not accept an adapter LUID. The [D3D12 implementation](https://github.com/libsdl-org/SDL/blob/release-3.4.22/src/gpu/d3d12/SDL_gpu_d3d12.c#L9120-L9146) asks DXGI for adapter zero using the selected power preference. On this machine, both preference settings reported AMD Radeon 780M Graphics. The SDL GPU device properties report a name and driver information, not a LUID, so the preference cannot prove the required hardware tier. Windows reported the Radeon and a GameViewer virtual display adapter, with no discrete adapter present. Keep automatic promotion disabled. If acceleration is needed, add a narrowly scoped native path that creates a device from a chosen LUID and checks the actual device before use. Validate CPU → integrated → discrete selection on hybrid hardware first.

## Future timed frames

Reuse placement, composition, output selection and recovery for still images, screenshots and playback. A scheduler outside the surface owns timestamps, seek generations, frame duration, loop disposal and audio synchronization. Bound the playback queue by bytes and duration. Drop obsolete presentation frames on seek or overload. Keep [recording and confirmed export](media-plugins.md#video-screenshots-and-recording) on independent acknowledged paths.

The real-frame probe used SDL's IYUV update for three-plane YUV420P and SDL's native NV12 update for Media Foundation output. The pinned Rust [`sdl3` binding](https://docs.rs/sdl3/0.24.0/sdl3/) exposes `Texture::update_yuv` for planar IYUV/YV12 but not a high-level NV12 updater. Its pinned SDL system bindings expose [`SDL_UpdateNVTexture`](https://wiki.libsdl.org/SDL3/SDL_UpdateNVTexture). If the production path keeps NV12, wrap that call in a validated `glint-platform` API with plane-length, pitch and thread checks. This remains an SDL/platform adapter and does not require a CPUI pixel-format change.

Start with prepared CPU frames. NV12 and P010 require separate plane dimensions, strides, chroma placement, range, matrix, primaries and transfer function. A future native texture lease must identify its device and synchronization point and release on the owner thread after the last read. Require a CPU recovery plan before enabling that path. Keep GPU handles outside the proposed decoder ABI.

## Prototype evidence

The Windows 11 x64 checks use CPUI 0.4.3 and SDL 3.4.22. The [viewer tests](../../crates/glint-app/src/surface/viewer_tests.rs) exercise the application. The [standalone renderer probe](probes/sdl-media-surface.cpp) uses a hidden SDL window. Separate visible-window probes checked SDL child attachment, decoded image presentation, CPUI input, desktop alpha composition and cleanup.

- **Interaction.** A 640 × 360 window at 100% scaling displayed a photograph and a single CPUI button. A desktop click zoomed in and Enter restored the initial view on both software and D3D11. At 0%, 50%, 94% and 65% panel opacity, 25,680 samples per state differed from the expected blend by at most one channel step out of 255. The probe used two prepared crops and full-layer readback for validation. A separate opaque-toolbar trial exercised resize, fullscreen and injected initialization failure. Active device removal remains untested.
- **Native child window.** A fresh release run decoded synthetic Gray8 and RGB8 PNGs through `glint-media` and displayed them using SDL's software renderer on a child HWND inside CPUI. The child tracked 860 × 620 and 1120 × 760 window sizes and entered and exited full screen. The grayscale ramp and RGB gradient were visible. Tab followed by Enter activated the CPUI toolbar while the child remained attached. A coordinate mouse click at the covered toolbar position did not activate it. The screenshot showed the opaque child hiding the toolbar. Closing the SDL child restored CPUI painting, and closing the parent exited the probe. This confirms the child-window image path and its composition/input limitation.
- **Separate-window overlay diagnostic.** A fresh run kept the SDL child but added a transparent, always-on-top CPUI window clipped to the media rectangle. The RGB gradient remained visible under the overlay. A coordinate mouse click and `Enter` each activated its button. It followed a resize from 860 × 620 to 1120 × 760 and full-screen entry and exit. Closing the SDL child removed the overlay and revealed the CPUI painter, and closing the parent exited. Earlier study evidence reports minimize and restore alignment, which was not repeated in this run. This proves desktop alpha composition across two windows and a polling workaround. It does not prove same-window composition, host accessibility integration or a production-safe lifecycle.
- **Glint software bridge.** The offscreen viewer tests decode synthetic 1440 × 440 Gray8 and RGB8 PNGs and zoom from 50% to 100%. The presenter receives a 1080 × 440 region including the pan margin. The tests check every visible pixel, hide the toolbar, restore it with Tab and compare the composed frame after a rejected upload and an injected blit failure. Tab, Enter and Space activate the full-screen controls. Separate RGBA8 tests compare fitted and native views against the reference path on both themes. The [presenter tests](../../crates/glint-platform/src/sdl_presenter.rs) cover all 256 alpha values, repeated uploads, odd-width regions touching the last pixel, unsupported layouts and excessive dimensions. These tests do not sample the physical display.
- **Prepared-frame presenter.** The [standalone SDL probe](probes/sdl-media-surface.cpp) creates a texture from one still-image surface, updates a streaming RGBA8 texture with four successive frame patterns, and updates an NV12 texture with three luma levels. Each step reads the center pixel, then presents. Software and D3D11 passed on Windows 11 x64. NV12 output was neutral and monotonic, within three code values between RGB channels. The window is hidden and all content is synthetic. This does not validate a physical display, a decoder, playback timing, audio, odd dimensions, broader color matrices, P010, device loss or CPUI composition.
- **Storage.** For a synthetic 7680 × 4320 RGB8 source scaled to 960 × 540, median live process private memory was about 100 MiB with direct CPU drawing, 229 MiB with software textures and 391 MiB with D3D11 textures. Five trials used nearest sampling and a retained source. These samples exclude separate GPU accounting and do not establish peak memory or a switching threshold.
- **Devices.** A new SDL 3.4.22 probe obtained the actual D3D11 device through SDL renderer properties, queried its DXGI adapter and matched that adapter's LUID to enumeration index zero. It reported AMD Radeon 780M Graphics. Separate SDL GPU D3D12 creation with low-power preference enabled and disabled reported the same adapter name. SDL GPU properties did not expose the adapter LUID. Windows listed the Radeon and a GameViewer virtual display adapter. There was no discrete GPU for a hybrid-tier test. The local adapter identity is intentionally omitted from this document.
- **Decoding.** The current Glint pipeline opened 23 of 24 public samples across nine formats and rejected AVIF. [SDL 3.4.22](https://github.com/libsdl-org/SDL/blob/release-3.4.22/src/video/SDL_surface.c#L3114-L3141) opened the ten BMP and PNG samples. SDL3_image 3.4.10 with optional libraries opened 23 through `IMG_Load`. The remaining GIF needed the animation API. The add-on returned 8-bit layouts for the Gray16 PNG and TIFF and retained the unrotated dimensions of an EXIF JPEG. Successful loading alone cannot establish editing fidelity.

## Delivery and acceptance

| Increment | Evidence required |
| --- | --- |
| 1. Prototype the SDL software presenter in the media region | Keep CPU as the default. Display the software target's pixels inside the existing viewer. Define frame layout, color, stride, ownership, resize and fallback behavior. |
| 2. Resolve same-window CPUI composition | Use the upstream proposal and a small Glint integration to test a translucent toolbar above the media, pointer capture, keyboard focus, accessibility, DPI, full-screen, minimize and teardown. Do not ship a second top-level overlay that polls screen coordinates. |
| 3. Qualify frame updates and recovery | Feed decoded image views and prepared NV12 frames through the same surface. Cover stale generations, odd dimensions, bad strides, upload failure, device loss and return to CPU without losing edits. Keep decode and playback scheduling outside the presenter. |
| 4. Qualify hardware selection | Test integrated-only, discrete-only, hybrid, virtual output and unknown-adapter cases. Confirm the created device and bounded fallback. Compare equal-quality 4K and 8K fits, repeated zoom and idle. Record first present, warm median and p95, missed deadlines, private and device memory peaks, idle wakeups and memory after close. Keep automatic promotion disabled until the policy is supported by measurements. |
| 5. Add real playback | Connect a selected decoder and bounded scheduler to the prepared-frame contract. Validate timestamps, seeking, frame dropping, audio synchronization, sustained playback and device loss. Keep recording and confirmed export lifetimes independent. |

For implementation changes, follow [testing and CI](testing.md), the [performance measurement plan](performance.md#what-to-measure) and the [review checklist](review.md). Put desktop scenarios in [e2e](../../e2e/) and use synthetic fixtures. Keep private files, screen contents and machine identifiers out of test logs.

[Architecture](architecture.md) · [Image pipeline](image-pipeline.md) · [Development standards](README.md) · [中文目录](../zh-CN/development/README.md)
