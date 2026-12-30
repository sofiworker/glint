# Media architecture and native plugins

[Architecture](architecture.md) · [Development standards](README.md) · [中文目录](../zh-CN/development/README.md)

**Status — Built-in still images and the current video baseline are implemented.** The [workspace](../../Cargo.toml) now contains six crates. [`glint-plugin-api`](../../crates/glint-plugin-api/) is a safe metadata placeholder for the single plugin foundation. The shared host lifecycle and resource governor, provider discovery, typed capability APIs, native loading and binary compatibility remain planned. Windows x64 is the first supported desktop. No plugin SDK or binary compatibility guarantee exists yet. See the [unified plugin foundation](plugin-system.md) for the shared host and capability-type model.

Glint should ship common codecs as built-in providers and let users install specialist codecs as native libraries without rebuilding the application. A camera RAW decoder is the first proposed plugin. The same registry should serve the file picker, folder navigation, command-line opens, drops and image information.

[Crates](#crate-boundaries) · [Provider selection](#providers-and-format-selection) · [Video decoder feasibility](#video-decoder-provider-feasibility) · [Related Rust candidates](#related-rust-decoder-candidates) · [Plugin ABI](#native-plugin-contract) · [Image decoder](#image-decoder-v1) · [Frames and color](#frames-color-and-memory) · [Video and capture](#video-screenshots-and-recording) · [Delivery](#delivery-and-verification)

## Crate boundaries

| Owner | Responsibility |
| --- | --- |
| [`glint-core`](../../crates/glint-core/src/lib.rs) | Keep geometry, source pixel coordinates, crop bounds, clip ranges and edit decisions independent of codecs, OS handles and UI types. |
| [`glint-media`](../../crates/glint-media/src/lib.rs) | Own the built-in codecs, frame layout, color conversion, resampling, edits and PNG encoder. Add safe provider interfaces as the registry evolves. |
| [`glint-plugin-api`](../../crates/glint-plugin-api/) | Define the shared host ABI version, typed capability declarations, manifest validation and matching Rust metadata. The current crate is a safe placeholder and does not load code. |
| [`glint-platform`](../../crates/glint-platform/src/lib.rs) | Handle exclusive file publication and native device resources. Add native library loading here. Implement the safe provider interfaces for native codecs and plugins. Keep raw pointers, unsafe calls and thread-affine cleanup here. |
| [`glint-app`](../../crates/glint-app/src/desktop.rs) | Register providers, apply user choices, schedule work, cancel obsolete requests and coordinate shutdown. |
| [`glint-ui`](../../crates/glint-ui/src/viewer.rs) | Request a view at a physical size, maintain interaction state, draw the result and localize failures. |

Each arrow points from a crate to its proposed Cargo dependencies.

```text
glint-app      -> glint-ui, glint-media, glint-platform, glint-core
glint-ui       -> glint-media, glint-core
glint-platform -> glint-media, glint-plugin-api, glint-core
glint-media    -> glint-core
glint-core, glint-plugin-api -> no other Glint crate
```

The app injects providers into the registry. This keeps `glint-media` testable without a desktop and lets the ABI evolve independently of internal Rust types. Start with modules under `crates/glint-media/src/` for images, buffers, color and the registry. Add video and audio modules when they have callers. Keep first-party workspace members under `crates/`. An installed plugin directory holds binaries and metadata.

## Providers and format selection

| Provider | Initial use | Selection criteria |
| --- | --- | --- |
| [Built-in decoder](../../crates/glint-media/src/decode.rs) | [`image`](https://docs.rs/image/) with PNG, JPEG, BMP, GIF, WebP, TIFF, ICO and QOI enabled individually | Select by signature. Open GIF and WebP as stills and TIFF at the first page. Honor orientation metadata exposed by the codec. |
| [Built-in PNG encoder](../../crates/glint-media/src/encode.rs) | Stream with the `png` crate | Retain integer precision and layout. Convert 16-bit samples to network order in bounded blocks. Check stream completion before publishing. |
| Installed native libraries | Evaluate [`rawler`](https://crates.io/crates/rawler) or [LibRaw](https://www.libraw.org/) for camera RAW. HEIF, JPEG XL and PSD are other candidates. | Check actual camera models, sample files, target support, maintenance, transitive libraries and distribution terms. |

The built-in path runs with no platform codec fallback. `image` uses `zune-jpeg` at full resolution. `jpeg-decoder` adds reduced-IDCT previews without Rayon for unrotated JPEGs of at least four million pixels that fit at half size or smaller and have no reported ICC profile. The preview is optional. Include bundled codecs and their transitive dependencies in the [release review](../../release/README.md).

Each registration describes a stable provider ID, format IDs, extensions, display names and supported operations. One provider can implement several capabilities. Use extensible format IDs so adding a format does not require another arm in the viewer's [format label match](../../crates/glint-ui/src/viewer/info.rs). The [picker](../../crates/glint-ui/src/viewer.rs) and [folder index](../../crates/glint-app/src/loader/folder.rs) already share the [built-in extensions](../../crates/glint-media/src/lib.rs). Extend that list with enabled registrations.

1. Use extensions to filter the picker and directory listings. For an explicit open, probe a bounded prefix of the actual content even when the extension is missing or wrong.
2. Select a matching provider that supports the requested operation. Prefer an explicit user choice, then built-ins and enabled plugins. Break ties by stable provider ID. Reject duplicate provider IDs.
3. Try the next candidate on an unrecognized format or unsupported capability. Preserve distinct errors for corrupt input, I/O, cancellation and resource limits. Never retry a failed allocation through a different codec to evade the budget.
4. Bind the selected provider and source identity to the document. Reject late results from a superseded request. If the source changed before a deferred read, preserve the current edits and report the change.

## Video decoder provider feasibility

The initial Windows prototype uses a pure-Rust provider first and the Windows system decoder as a capability fallback. This keeps format choice in `glint-media` and frame presentation in the SDL media surface. A fallback is eligible only for a classified unsupported container, codec or provider capability. Do not retry corruption, cancellation, invalid dimensions or resource-limit failures through another provider.

| Candidate | Local prototype result | Project fit and remaining work |
| --- | --- | --- |
| [OxideAV](https://crates.io/crates/oxideav-meta/0.0.8) | The pinned probe used `oxideav-core` 0.3.0, `oxideav-meta` 0.0.8 and explicit MP4, MOV, Matroska, AVI and Ogg plus H.264, HEVC, AV1, VP8, VP9, FFV1, Theora and MPEG-4 features. It decoded 11 of 12 samples. A real H.264/YUV420P frame also reached SDL's software IYUV texture path. | The probed core and codec crates declare MIT, which the current release allow-list accepts. The full transitive feature graph still needs a Cargo About license scan. The crate versions are still 0.x. WMV2 is not registered by the tested feature set. Measure representative resolutions and inspect decode correctness, color metadata, seeking and sustained playback before choosing it for production. |
| [zvidlib](https://crates.io/crates/zvidlib) | The pinned 0.5.1026 probe used `HardwarePreference::Avoid` and passed 8 of 12 samples to SDL's software renderer. The local H.264 MP4 case also completed teardown cleanly in this mode. | Its H.264 pure-Rust backend was added in [issue #708](https://github.com/lsegal/zvidlib/issues/708) and [PR #721](https://github.com/lsegal/zvidlib/pull/721). `Avoid` matches Glint's CPU-first choice. The same sample with `Prefer` or `Require` decoded five frames, then crashed while dropping the reader with `0xc0000005`. The probe did not identify the selected native backend, and no matching public teardown report was found in an issue search. Keep the hardware path disabled pending a fix and reliable release. See the complete matrix below. |
| [Windows Media Foundation Source Reader](https://learn.microsoft.com/en-us/windows/win32/medfound/source-reader) | A Windows SDK probe decoded and presented 10 of the 12 samples as NV12 through SDL. H.264, VP8, VP9, 10-bit VP9, HEVC, AV1, MPEG-4 and WMV2 cases passed on this machine. FFV1 in MKV and Theora in Ogg did not open through this path. | Reuses the Windows API and the existing `windows` binding dependency. [Codec availability](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/supported-codecs) varies by OS image, optional codec package and device. The local HEVC and AV1 success is not a system-wide guarantee. Query or attempt the specific capability at runtime and retain a clear unsupported result. |
| [ffmpeg-the-third](https://crates.io/crates/ffmpeg-the-third/6.0.0%2Bffmpeg-9.0) with FFmpeg 8.1.4 shared libraries | The Rust wrapper decoded all 12 samples. `libswscale` converted decoded YUV420P and YUV420P10LE frames to RGBA before SDL software presentation. | Strong compatibility comparison, but not eligible under the current release configuration without a licensing and packaging decision. The wrapper declares WTFPL, which is not in [`release/licenses/about.toml`](../../release/licenses/about.toml). The linked FFmpeg build is LGPL, and FFmpeg's optional components can have different terms. Shared DLL deployment, notices and LGPL compliance require review. The binding build also used FFmpeg development headers and libclang. |
| [video-rs](https://github.com/oddity-ai/video-rs) | Not tested. | Its upstream README describes it as work in progress and says it depends on `ffmpeg-next`. Keep it out of the first implementation unless that status and dependency chain change. |

The test corpus starts from MDN's [CC0 flower MP4 and WebM samples](https://interactive-examples.mdn.mozilla.net/pages/tabbed/video.html). Short local test variants covered the combinations below. This is a small codec/container smoke corpus, not broad real-world content coverage. “Pass” means at least 60 frames decoded. The zvidlib, FFmpeg and Media Foundation probes also presented passing frames in an SDL software-renderer window. OxideAV's full matrix was decode-only apart from the separate H.264/IYUV-to-SDL case.

| Container and codec | OxideAV | zvidlib `Avoid` | FFmpeg wrapper | Media Foundation |
| --- | --- | --- | --- |
| MP4, H.264 | Pass | Pass | Pass | Pass |
| MOV, H.264 | Pass | Pass | Pass | Pass |
| MKV, H.264 | Pass | Pass | Pass | Pass |
| WebM, VP8 | Pass | Pass | Pass | Pass |
| WebM, VP9 8-bit | Pass | Pass | Pass | Pass |
| WebM, VP9 10-bit | Pass | Pass | Pass | Pass |
| MP4, HEVC | Pass | Pass | Pass | Pass |
| MKV, AV1 | Pass | Pass | Pass | Pass |
| AVI, MPEG-4 Part 2 | Pass | Unsupported | Pass | Pass |
| MKV, FFV1 | Pass | Unsupported | Pass | Unsupported |
| WMV, WMV2 | Unsupported | Unsupported | Pass | Pass |
| Ogg, Theora | Pass | Unsupported | Pass | Unsupported |

The zvidlib column used the exact 0.5.1026 release and `HardwarePreference::Avoid` for every sample. Its eight passing cases each decoded at least 60 frames and reached SDL's software renderer as RGBA8. It does not demux the AVI, Ogg or WMV samples in this corpus and did not decode the FFV1 track. The 10-bit VP9 Media Foundation sample negotiated NV12 output, which is an 8-bit presentation path. This confirms display capability, not preservation of source precision. The probes did not include audio, captions, odd dimensions, variable frame-rate timing, seek, cancellation, corrupt-file recovery, long playback, HDR color management or device removal. They did not run inside Glint.

For teardown, the same small H.264 MP4 probe was run with zvidlib's hardware preference set to `Prefer`, `Require` and `Avoid`, without SDL. `Prefer` and `Require` each produced five RGBA8 frames and then exited with Windows status `0xc0000005` while dropping `ExactFrameReader`. `Avoid` produced the same frames and exited normally. The probe does not expose which `Prefer` or `Require` backend accepted the stream, so this does not identify a fault in Media Foundation, D3D11 or another individual backend. A search of the upstream issue tracker found no matching public teardown report at the time of this check.

A separate ordered-candidate check ran the OxideAV probe first and invoked the Media Foundation probe only after an OxideAV failure. H.264 succeeded in OxideAV, so the system fallback was skipped. WMV2 returned OxideAV's `FormatNotFound`, then Media Foundation decoded and presented 60 NV12 frames. This confirms that the proposed order can cover this local unsupported-codec case. The probes ran as separate processes with separate windows, so same-session recovery, decoder teardown, and continuous playback handoff remain unverified.

### Related Rust decoder candidates

This survey separates decoder libraries from complete playback engines. Support matrices and conformance claims below come from upstream documentation. zvidlib was tested locally against the complete 12-sample corpus in the `Avoid` mode described above.

| Candidate | Shape and published support | Fit and open questions |
| --- | --- | --- |
| [zvidlib](https://crates.io/crates/zvidlib) | Pre-1.0, MIT, Rust 1.85 minimum. The 0.5.1026 corpus probe passed 8/12 samples in `HardwarePreference::Avoid`, with RGBA8 frames presented through the SDL 3 software renderer. The H.264 pure-Rust backend was added in upstream [issue #708](https://github.com/lsegal/zvidlib/issues/708) and [PR #721](https://github.com/lsegal/zvidlib/pull/721). | The default features enable every codec and hardware support. Prefer explicit feature selection and review the whole graph. The probe still compiled cpal and shared syntax crates. Use `Avoid` to require the pure-Rust path. `Prefer` and `Require` both crashed during H.264 reader teardown after five decoded frames on this machine, with no backend identity in probe output. Glint should not enable those settings until teardown succeeds. Audio clocking, cancellation, long playback, same-session system fallback and license notices remain to verify. |
| [alhazen-core](https://crates.io/crates/alhazen-core) | Pre-1.0, Apache-2.0 with a required NOTICE, Rust 1.92 minimum. This is a UI-independent player engine with frame timing, seeking, audio output, CPU frame formats, pure-Rust decoders and optional platform decoders. Upstream documents Windows Media Foundation for H.264 and HEVC, with pure-Rust paths for AV1, VP8, VP9 and ProRes. | It is the closest player-engine comparison and may avoid writing the playback scheduler. H.264 and HEVC rely on Windows' decoder rather than a pure-Rust primary path. Its default backend order prefers platform decoders for supported cases, and the optional external FFmpeg CLI can be disabled. Test frame delivery into SDL, exact stream support on Glint's Windows build, and whether its backend policy can match the project requirement. |
| [remade-ffmpeg](https://crates.io/crates/remade-ffmpeg) | Pre-1.0, Apache-2.0, Rust 1.85 minimum. A modular pure-Rust decode, filter, encode and mux pipeline. Upstream lists H.264, HEVC, AV1, VP9 and audio codecs, with MP4/MOV, Matroska/WebM, Ogg and AVI among its containers. | A strong pure-Rust coverage comparison with a broader container list than OxideAV's tested feature set. It does not supply the desired Windows system-decoder fallback or a ready-made Glint playback scheduler. The implementation and API are still pre-1.0, and the upstream conformance and performance results need local verification. |
| [GStreamer Rust bindings](https://docs.rs/gstreamer/latest/gstreamer/) | Rust bindings to the native GStreamer framework and its separately installed decoder plugins. | Worth considering only if Glint is willing to package or depend on a GStreamer runtime and plugin set. It is a cross-platform pipeline framework, not a self-contained pure-Rust decoder dependency. A native Windows packaging and license review is required. |
| [ffmpeg-next](https://docs.rs/crate/ffmpeg-next/latest) | Safe Rust bindings over native FFmpeg. The upstream crate says it is in maintenance mode. | Broad compatibility is useful as a reference, but it retains native FFmpeg build, deployment and license review. This does not remove the concerns found in the existing FFmpeg wrapper probe. |
| [rav1d](https://crates.io/crates/rav1d) and [rusty_h264](https://crates.io/crates/rusty_h264) | Standalone Rust codec projects for AV1 and H.264 respectively. | Useful codec components, not complete replacements for demuxing and multi-codec playback. Evaluate them only if Glint chooses a modular codec stack. |

Keep OxideAV plus Media Foundation as the current experimental baseline because that is the only tested ordering so far that matches pure-Rust first and the Windows system decoder after an unsupported-format result. Do not replace it based on published feature lists. The next comparison should run zvidlib against the same corpus, record unsupported pairs as well as successes, and verify the actual decoder selected. Consider alhazen-core separately as a playback-engine option rather than comparing it only as a codec.

## Native plugin contract

Use in-process native libraries. A Rust plugin built as a `cdylib` named `glint_raw` produces `glint_raw.dll` on Windows, `libglint_raw.so` on Linux or `libglint_raw.dylib` on macOS. Linux and macOS retain their current unsupported status until implemented and verified. Other languages can implement the same platform C calling convention.

### Discovery and trust

Discover metadata for explicitly installed, enabled plugins in designated plugin directories. The proposed manifest lists the provider ID, plugin version, target OS and architecture, ABI major, library filename, capabilities and format hints. Read it without executing the library. Load a candidate on demand using its resolved absolute path inside the installation directory and restrict dependency lookup to trusted locations. Never search the opened image's directory or the current working directory for plugins.

Loading native code can run initialization before the entry point returns. Establish trust before loading. An in-process plugin inherits Glint's privileges and can crash the application. Metadata checks and buffer validation provide no sandbox. A plugin update takes effect on restart in the first version.

### Entry point and compatibility

Export one symbol, `glint_plugin_entry`, with C linkage. The following C declarations illustrate the proposed negotiation and ownership model. The SDK must settle field layouts, numeric codes and calling conventions on each target before publication.

```c
#include <stdint.h>

typedef struct {
    const uint8_t *data;
    uint32_t length;
} GlintText;

typedef struct {
    uint32_t struct_size;
    uint32_t kind;
    uint32_t api_version;
    uint32_t table_size;
    const void *functions;
} GlintCapability;

typedef struct {
    uint32_t struct_size;
    uint32_t abi_version;
    GlintText id;
    GlintText name;
    GlintText version;
    uint32_t capability_count;
    const GlintCapability *(*get_capability)(uint32_t index);
    void (*shutdown)(void);
} GlintPluginApi;

const GlintPluginApi *glint_plugin_entry(uint32_t host_abi_version);
```

- The argument selects the ABI major. Return null for an unsupported major. Keep plugin release versions separate from host ABI and capability versions.
- Check the returned ABI major and required prefix size before reading the rest of each table. Bound counts and UTF-8 byte lengths. Verify the ID and advertised capabilities against the manifest. Check every required function pointer. Ignore unknown optional capabilities and trailing fields. Incompatible field or ownership changes require a new major.
- Enumerate indices from zero up to but excluding `capability_count`. A missing descriptor within that range invalidates registration. Each supported kind and version selects a specific function table. Require at least one usable capability.
- The plugin owns the immutable tables and text through shutdown. Rust declarations use `#[repr(C)]`, fixed-width integer codes and `extern "C"` functions. Keep Rust enums, trait objects, `String`, `Vec`, `Arc` and exceptions on their own side of the ABI. Return explicit status codes. The [Release profile](../../Cargo.toml) aborts on panic.

### Image decoder v1

The first capability is `IMAGE_DECODER`. A session operates on a single source. Calls are synchronous on a worker and serialized per session. The host owns a bounded, read-only source interface with a length and a random-access read callback. It keeps the source alive until the session closes.

| Operation | Contract |
| --- | --- |
| `probe` | Inspect a borrowed prefix. Return a format match, no match or a classified failure. |
| `open` | Return an opaque, plugin-owned session on success. The plugin releases partially initialized state on failure. |
| `metadata` | Report source dimensions, orientation, available outputs, color metadata and optional thumbnail, scaled preview and region support. |
| `plan_decode` | Accept a thumbnail, fitted preview, region or full-image request. Return exact output dimensions, pixel format, plane layout and required capacity before allocation. |
| `decode_into` | Fill host-owned writable planes for the agreed plan. Poll a host cancellation callback during long work. The plugin borrows buffers and callback context only for the duration of the call. |
| `close` | Release the session exactly once on its owning worker, including after cancellation or failure. |

Use half-open regions in oriented source pixels. Apply orientation once across preview, region and full decode. Express target dimensions in physical pixels. A plugin may reject an optional request. The host can use a larger decode and downscale only when the byte budget permits it.

The host validates the plan, allocates or reuses storage and passes a descriptor to `decode_into`. The plugin writes directly into the supplied planes. A possible CPU buffer layout follows.

```c
#include <stdint.h>

typedef struct {
    uint8_t *data;
    uint64_t length_bytes;
    uint64_t row_stride_bytes;
} GlintPlane;

typedef struct {
    uint32_t struct_size;
    uint32_t width;
    uint32_t height;
    uint32_t pixel_format;
    uint32_t plane_count;
    GlintPlane planes[4];
} GlintImageBuffer;
```

- Validate nonzero dimensions, the exact plane count required by the selected format (one to four), sample alignment, non-overlap and each plane's own subsampled dimensions. Reject unknown layouts.
- Require a positive stride of at least one active row. Compute `row_bytes` and `(rows - 1) × row_stride_bytes + row_bytes` with checked arithmetic. Verify the result fits both the address space and the accessible byte length.
- Publish active pixels only on success. Discard partial output on failure and never expose row padding. Each allocator releases its own storage. This avoids an extra copy at the plugin boundary while allowing codec scratch space.

Keep the library loaded while any function, callback or session can refer to it. On shutdown stop admission, request cancellation, wait for in-flight calls, close sessions, call `shutdown` once and release the library last. Never unload code that is still executing. An unresponsive in-process codec cannot be forcibly cancelled safely. See [FFI safety](safety.md), [worker lifetimes](concurrency.md) and [privacy](error-handling.md).

## Frames, color and memory

The [on-demand image decoding and display draft](image-pipeline.md) details stage 2. It covers how the host chooses a decode plan, when to convert colors and [where CPUI can be extended](image-pipeline.md#cpui-043-and-extension-options).

The current [decoder](../../crates/glint-media/src/decode.rs) fills a [PixelFrame](../../crates/glint-media/src/frame.rs) in its decoded integer layout. Grayscale and RGB each support optional straight alpha and 8 or 16 bits per channel. Palette expansion, JPEG YCbCr conversion and other codec transformations can already have occurred. Floating-point layouts are unsupported. `PixelFrame::view()` exposes a borrowed `FrameView` with the layout, packed bytes and stride for the SDL presenter, so a presenter does not need to decode or normalize the source again. The [viewer](../../crates/glint-ui/src/viewer.rs) shares the working frame and can cache a fitted [display raster and detail region](../../crates/glint-ui/src/viewer/raster.rs). A JPEG preview still leads to full decoding. Two full images can overlap during navigation.

[Color conversion](../../crates/glint-media/src/color.rs) uses `moxcms` for supported RGB ICC profiles up to 4 MiB. It converts once into sRGB at the decoded precision before editing, which can clip out-of-gamut values. Without a usable profile, assume sRGB and report the status in Image information. Export marks the output as sRGB and omits source metadata. Display and clipboard use straight RGBA8. There is no monitor-profile conversion or HDR output.

Separate the source document and its edits from replaceable display frames. A future multi-plane `PixelFrame` should describe dimensions, pixel layout, alpha mode, color information and storage. Timed streams attach presentation time and duration in a declared time base. Keep these distinctions explicit.

| Property | Examples | Policy |
| --- | --- | --- |
| Encoded source | JPEG, PNG, RAW, video stream | Retain source identity and decoding options for later reads. |
| Pixel layout and precision | Gray8, RGB8, RGBA8, BGRA8, RGB16, RGBA16F, NV12, P010 | Preserve useful decoder precision and layout when supported. Describe each plane and distinguish opaque, straight and premultiplied alpha. |
| Color interpretation | ICC profile, primaries, transfer function, YUV matrix and range | Track unknown values. Define fallback assumptions explicitly. Convert for the display or export target and test high-bit-depth and wide-gamut samples. |
| Storage | Owned CPU planes, pooled buffers, GPU texture leases | Reuse only after the last consumer finishes. Keep native device handles and synchronization in the platform layer. V1 plugins exchange CPU planes only. |

The CPUI fallback `Frame::pixels_scaled` consumes packed straight RGBA8. The default Windows [SDL software presenter](media-surface.md#current-software-path) renders still-image regions and timed frames through the same platform boundary. Timed video is scheduled by glint-app and composed in the CPUI host window. Produce a display raster at the requested size when the selected presenter needs it and reuse it until the source, edits, viewport or display profile changes. Keep enough source information to request full precision on demand for edits, clipboard output and export. Apply any required output conversion explicitly.

The current viewer retains a full editable frame, including Gray8 for supported grayscale sources. For layouts other than RGBA8, the worker renders the visible area and up to a quarter of its span on each side for panning. Coordinates are in the output grid so region boundaries do not change sampling weights. A cached overview can cover motion while the worker prepares the new region. Full-size clipboard conversion still requires a complete RGBA8 buffer. Deferred source reads are future work.

A tightly packed 7680 × 4320 RGBA8 image takes 126.56 MiB. At the same dimensions RGB8 takes 94.92 MiB and Gray8 takes 31.64 MiB. A 960 × 540 RGBA8 preview takes 1.98 MiB. These figures describe pixel storage alone. Track source buffers, old and new frames, previews, scratch space and GPU allocations separately. The decoder limits each file and each decoded frame to 256 MiB and each frame to 64 × 1024 × 1024 pixels. These limits do not cover total process memory. Bound aggregate in-flight work as more providers are added. Evict disposable previews before sacrificing unsaved edits.

### Example — opening a camera RAW file

1. Probe the file, select the RAW provider and read dimensions, orientation and available previews.
2. Request an embedded JPEG if suitable. Otherwise ask the plugin to develop a preview at the requested size. Treat the embedded camera rendering as provisional.
3. On zoom, request sufficient detail for the visible region. For a full-quality edit or export, develop from the source with the chosen settings, including white balance, demosaicing when applicable and color conversion.
4. Apply edits in source coordinates. Never silently substitute the embedded preview for a full-quality export. Preserve the source and edits if development fails.

## Video, screenshots and recording

Share frame descriptions, color handling, buffer lifetimes and capability lookup. Give each workflow its own scheduling and completion rules.

The host-side [media surface](media-surface.md#future-timed-frames) presents prepared views and timed frames. CPUI hosts the window and controls. Playback schedules frames. Decoder plugins, recording and confirmed output keep their own lifetime and completion contracts.

| Workflow | Proposed path | Lifetime and overload behavior |
| --- | --- | --- |
| Still images and screenshots | Decode a file or acquire one authorized capture frame, then use the same editor and export path. | Own the pixels or retain a valid texture lease before releasing the capture frame. Keep unsaved edits if export fails. |
| Animated images and video playback | Decode timed frames. Handle animation composition, disposal and loop counts separately from video demuxing, seeking and audio synchronization. | Bound queues by bytes and duration. Invalidate stale frames on seek and drop late presentation frames when appropriate. |
| Video editing | Resolve [clip ranges](../../crates/glint-core/src/video.rs) on the timeline. Decode, apply edits and render a preview or feed an encoder. | Replace stale previews. Preserve the edit list and acknowledge completion or cancellation of every confirmed export. |
| Screen recording | Prefer Windows Graphics Capture → D3D11 texture → GPU conversion to NV12 or P010 → hardware encoder → muxer. Synchronize audio with the same clock. | Negotiate device support, count dropped frames, report sustained overload and drain encoders before finalizing the file. Measure CPU readback when required. |

Keep capture authorization and session ownership in the application and platform layers. The [availability probe](../../crates/glint-platform/src/windows/capture.rs) is independent of [GDI screenshots](screenshot-capture.md) and [the current silent recorder](screen-recording.md). The latter uses a D3D11 region readback and a Media Foundation sink. Direct GPU conversion and audio remain proposed work. Image encoders, filters, video and audio codecs, demuxers, muxers and capture sources need separate versioned contracts as they mature. GPU sharing also needs device identity, synchronization and release rules before it crosses an ABI boundary.

## Delivery and verification

| Stage | Evidence required |
| --- | --- |
| 1. Move built-in still images and PNG encoding to `glint-media` | Run the existing [viewer checks](testing.md#gui-regression-checks) and [desktop scenarios](testing.md#desktop-end-to-end-tests). Verify identical orientation, crop, alpha, copy and export behavior. |
| 2. Add provider selection and deferred decoding | Test mismatched extensions, competing providers, failed previews, source replacement, cancellation and byte limits. Compare [Release measurements](performance.md#progressive-folder-navigation) for 4K and 8K browsing, first preview, full-quality readiness, peak memory and memory after close. |
| 3. Introduce `glint-plugin-api` and the native loader | Build a small independent test library. Compare C and Rust layout, alignment and offsets. Test missing symbols, version mismatch, truncated tables, invalid planes, cancellation and shutdown with a live session. Verify the host works with no plugins installed. |
| 4. Validate RAW as the first external codec | Use redistributable fixtures covering multiple cameras, missing previews, EXIF transforms and corrupt data. Verify that zoom and export use source detail and that originals remain unchanged. |
| 5. Extend to timed media and capture | Verify timestamps, queue limits, device loss, mixed DPI, HDR conversion, audio drift and playable output after stop on each supported target. |

Before publishing the SDK, agree on the exact manifest schema, trusted installation policy, numeric IDs and status codes, callback layouts, compatibility fixtures and supported target matrix. Keep these decisions versioned alongside the header.

[Architecture](architecture.md) · [Platform integration](platform.md) · [Review checklist](review.md)
