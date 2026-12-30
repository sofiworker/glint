# On-demand image decoding and display

**Status — Draft for review.** This proposal covers still images in stage 2 of the [media and native plugin plan](media-plugins.md#delivery-and-verification). The [current viewer](../cpui.md#image-viewer) still decodes the full image after a successful preview.

[Decisions](#decisions-for-review) · [Ownership](#document-and-frame-ownership) · [Requests](#planning-a-request) · [Color](#color-and-precision) · [CPUI](#cpui-043-and-extension-options) · [Verification](#migration-and-acceptance)

## Decisions for review

**Opening an image should commit a document and a usable view.** When a decoder can satisfy the viewport at reduced resolution, stop there. Request more detail when the viewport or an operation requires it.

| Decision | Proposed default | Trade-off |
| --- | --- | --- |
| What stays resident? | Retain the source identity, metadata, edits and a bounded view cache. Allow clean full frames to be evicted. | First zoom or export may need another read. |
| Who decides what to decode? | The host plans from the requested operation, per-file provider capabilities and memory budget. | Each provider must describe its output before the host allocates it. |
| When does color conversion happen? | Keep the source profile and decoded precision. Convert for the display, a specific edit or the output format. | Each consumer must state its color and precision requirements. |
| How should the viewer present pixels? | Keep the CPUI 0.4.3 painter as a fallback and move prepared views toward the [CPU-first SDL3 media surface](media-surface.md). | Same-window composition, accessibility and device recovery still need Glint integration. |

For example, a tightly packed 7680 × 4320 RGB8 image costs **94.92 MiB**. A 960 × 540 RGBA8 view costs **1.98 MiB**. Storing that view in RGB8 would save **0.49 MiB**. Avoiding a resident full frame has the larger potential benefit. These estimates cover pixel storage alone. Use the [Windows measurements](performance.md#still-image-codec-comparison) to compare total process allocations.

## Document and frame ownership

Today [`decode_progressive`](../../crates/glint-media/src/decode.rs) returns a full `PixelFrame`, the [viewer](../../crates/glint-ui/src/viewer.rs) treats a preview as temporary and [export](../../crates/glint-ui/src/viewer/export.rs) holds a shared frame. Simply returning the reduced frame as the original would give crop, copy and export the wrong pixels.

| Owner | Proposed state and responsibility |
| --- | --- |
| `glint-core` | Source coordinates, orientation-aware geometry and edit decisions. Crop rectangles are half-open in oriented source pixels. |
| `glint-media` | `ImageDocument` binds a document ID, source identity, provider ID, immutable metadata and revisioned edits. A `PixelFrame` describes the samples actually produced, including layout, alpha, color interpretation and source coverage. |
| `glint-app` | Own the registry instance, worker sessions, cache reservations and cancellation. Retain a stable source for deferred reads. A pasted image has no file to reopen, so keep its only source pixels until released. |
| `glint-ui` | Keep a document snapshot, viewport and the latest drawable result. Use document dimensions for geometry and the raster dimensions for drawing. No file reads or codec calls during layout or paint. |
| `glint-platform` | Adapt a future native decoder to the same safe provider interface. Own native handles, library lifetimes and thread-affine cleanup. |

The [information sheet](../../crates/glint-ui/src/viewer/info.rs) should distinguish the file's reported encoding, original dimensions, bit depth and profile from the decoder output and the current display cache. A palette PNG may decode to RGBA8. A JPEG may expose RGB8 after YCbCr conversion. Show unknown source fields as unknown. A fully opaque preview alone cannot establish that the source is opaque.

## Planning a request

Use a provider registry for discovery, a host policy for selection and an explicit sequence of operations for processing pixels. The following names describe internal contracts under review.

| Mechanism | Responsibility |
| --- | --- |
| `ImageDecoderProvider` | Probe bounded input and open an `ImageSession`. Follow the existing [provider selection rules](media-plugins.md#providers-and-format-selection). Register built-ins and trusted native adapters through the same interface. |
| `ImageSession` | Report metadata and available operations for this source. Offer a concrete plan through `plan_decode` and fill host storage through `decode_into`. Serialize calls and close on the owning worker. |
| `MediaPreferences` | Supply a provider preference and memory budget. Start with automatic selection. Keep these options separate from the quality required by each operation. |
| `DecodePlanner` | Turn an intent into candidate requests. Check coverage, precision, color, output size and cost. Reserve space before accepting a plan. |
| Events and hooks | Report progress, readiness, failure and cancellation by document and request ID. Observers cannot replace pixels or reorder work. Filters belong to an explicit edit sequence with declared input and output formats. |

Keep the Rust interfaces inside Glint. A DLL or SO uses the versioned [C function table](media-plugins.md#image-decoder-v1) and borrowed CPU planes. The first capability is image decoding. GPU handles, Rust trait objects and CPUI types stay on the host side.

### Internal interface sketch

These proposed types belong in `glint-media`. Use the existing [geometry types](../../crates/glint-core/src/image.rs) and keep codec-specific types private to each provider.

```rust
enum DecodeQuality {
    EmbeddedPreview,
    Reduced,
    SourceDetail,
}

enum DecodeRequest {
    Thumbnail { max_size: PixelSize },
    Fit { target: PixelSize },
    Region { source_rect: CropRect, target: PixelSize },
    Full,
}

trait ImageDecoderProvider {
    fn probe(&self, prefix: &[u8]) -> Result<ProbeResult, MediaError>;
    fn open(&self, source: ImageSource) -> Result<Box<dyn ImageSession>, MediaError>;
}

trait ImageSession {
    fn metadata(&self) -> &ImageMetadata;
    fn capabilities(&self) -> DecodeCapabilities;
    fn plan_decode(&mut self, request: &DecodeRequest) -> Result<DecodePlan, MediaError>;
    fn decode_into(
        &mut self,
        plan: &DecodePlan,
        output: &mut ImageBuffer,
        cancel: &Cancellation,
    ) -> Result<(), MediaError>;
}
```

`DecodeRequest` specifies the pixels to fetch. `DecodePlan` describes what the provider will actually supply. For example, a codec may offer 1920 × 1080 for a 1280 × 720 target. The host budgets for the larger allocation and resamples once. A plan is valid only for the session and source revision that produced it.

Carry `DecodeQuality` from the plan into the returned frame and cache. A browse request can accept a reduced frame. A copy or export requires `SourceDetail` covering the edited bounds at the requested precision and with the correct source or development settings. Even a full-size embedded JPEG from a RAW file remains an `EmbeddedPreview`. Reject an inadequate plan before allocation and check the same criteria on cache hits.

### From user action to pixels

| Action | First request | Completion rule |
| --- | --- | --- |
| Inspect file details | Read metadata | No raster required. Keep a missing profile distinct from an invalid or unsupported one. |
| Show a thumbnail | `Thumbnail(max_size)` | Accept an embedded preview with its own orientation and color description. |
| Open or fit the viewer | `Fit(target)` | Accept a suitable scaled decode at the physical display size. An embedded RAW preview may be provisional. Stop once the view is satisfied. |
| Zoom or pan | `Region(source_rect, target)` | Reuse cached coverage, then request missing detail. At 100% require source detail for the visible region. Keep the overview visible during loading. |
| Rotate, flip or crop | Record a source-coordinate edit | Update geometry and render the new view. Apply orientation exactly once. Preserve the source for undo and output. |
| Copy or save a PNG | Request source-quality coverage for the edited bounds, up to `Full` | Apply the captured edit revision to source detail. Never promote a reduced preview to a full-quality result. |

Targets are in physical pixels. Invert zoom, pan and edits when mapping a view back to the source. Include the filter footprint at region edges and sample on the same grid across adjacent regions. The existing [region renderer](../../crates/glint-media/src/display.rs) reads an already decoded frame. It does **not** provide region decoding from a file.

1. On open, select a provider and bind the source. Reuse a matching cached result if available. Ask the session for the smallest suitable output it supports.
2. Check the plan's quality, exact dimensions, source coverage, orientation, layout, color interpretation, row strides, plane capacities and estimated temporary memory. Check the [buffer invariants](safety.md#image-and-video-buffers) and the aggregate reservation before allocation. Publish only a complete, successful result.
3. If an optional operation is unavailable, try a larger supported decode within budget. A full-only provider can decode once, make the view and release the clean full frame. This reduces steady memory but can still incur the full peak. Return an unsupported result if no operation can supply the requested detail, or a resource error if none fits the budget. Preserve distinct I/O, corruption and cancellation outcomes.
4. Commit the navigation cursor and document together on the first accepted view. Keep the previous document on open failure. Reject late completions after navigation, edits, resize or close. A later detail failure leaves the accepted view available.

For an eligible large JPEG, reuse the existing [reduced JPEG path](../../crates/glint-media/src/decode.rs) and stop after the fit request. Keep its current restrictions on orientation, size and ICC until equivalent handling is verified. For a Gray16 PNG with only full decode available, preserve Gray16 during processing and derive the fitted view. For a future RAW provider, select its embedded JPEG for browsing when appropriate and request development from the RAW source for full-quality output.

## Color and precision

Keep file metadata, decoded samples and display output separate. Retain a bounded source profile and record any transformation the decoder already applied. A preview can have a different profile from its parent. Never apply the parent's transform a second time.

| Consumer | Processing order |
| --- | --- |
| CPUI view | Select coverage → interpret the frame profile → filter at sufficient precision with alpha weighting → produce straight sRGB RGBA8. Reuse compatible pixels directly when size, layout, alpha and color already match. |
| Editing | Apply geometric edits without changing sample depth or color. A color filter declares the working space and precision it needs. Keep the original and edit sequence available. |
| Copy and PNG export | Materialize the snapshot at source detail. Copy to sRGB RGBA8. For the first PNG implementation keep the existing sRGB output policy and supported integer precision. Convert supported profiles before setting the sRGB tag. |

Move the current [eager ICC conversion](../../crates/glint-media/src/color.rs) only when **both** display and [PNG output](../../crates/glint-media/src/encode.rs) handle source color. Use the documented sRGB assumption for untagged input. Flag unusable profiles in the information sheet. For a known unsupported profile, require an explicit fallback decision before a color-changing export. Never label unconverted wide-gamut samples as sRGB. Profile-preserving export, monitor profiles and HDR presentation need separate decisions and tests.

## CPUI 0.4.3 and extension options

The [lockfile](../../Cargo.lock) pins the version checked here. Direct input means the renderer accepts the borrowed source layout without an intermediate RGBA8 image. A renderer can still map each sample to its output color during drawing.

| Entry point | Verified behavior |
| --- | --- |
| [`Bitmap`](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui/src/ui/image.rs#L10-L222) | `from_rgba` requires exactly four bytes per pixel. `from_png` accepts grayscale and 16-bit PNG files and produces RGBA8. The optional JPEG and WebP constructors also produce RGBA8. |
| [`Frame::pixels` and `pixels_scaled`](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui-render/src/draw/frame.rs#L408-L451) | Read tightly packed, straight RGBA8. Short buffers draw nothing. A long enough buffer with the wrong layout is still interpreted as RGBA8. The scaled call uses unfiltered sampling. |
| [`custom_area`](https://cpui.io/components/custom-area/) and `App::paint` | Glint already uses this callback. It receives the same `Frame`. The [writable canvas](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui-render/src/draw/frame.rs#L80-L82) is private to the render crate. A Glint extension trait can wrap the public methods only. |

**Offscreen check.** On Windows x64 MSVC with Rust 1.100.0, draw one pixel at scale 1 over `0x152131` using both frame methods. Inputs of one, two and three bytes left the background unchanged. The four bytes `[128, 128, 128, 255]` produced `0x808080`. Loading synthetic 1 × 1 Gray8, Gray16, RGB8 and RGB16 PNGs through `Bitmap::from_png` returned four bytes each. This checks the input contract only. It cannot establish display color accuracy or performance.

### Where to extend rendering

The [media surface design](media-surface.md#decision) selects SDL3 as the shared presenter for prepared still and video frames. The default Windows build uses the [software presenter](media-surface.md#current-software-path) for image regions and timed video. Still output is an owned CPUI cache, while video output is borrowed during the same-window paint callback. A Windows probe passed still, RGBA8 and NV12 uploads through SDL software and D3D11. Keep CPUI painting available during recovery. Pixel-format handling stays in Glint.

1. **Glint's existing image path.** Keep the [worker](../../crates/glint-app/src/loader/resize.rs) and [view cache](../../crates/glint-ui/src/viewer/raster.rs) as providers of prepared display views. Preserve orientation, color, precision, crop, copy and export behavior while the presenter changes.
2. **CPUI composition boundary.** Prioritize the [external media layer](media-surface.md#external-layer-integration) for the shared prepared-frame presenter. Keep source pixel formats and decoding in Glint. Direct Gray8 and RGB8 [sampling in CPUI](https://github.com/DEEIX-AI/cpui/blob/1ae45c625a4f63c00e7c4814a406711393dda7bc/crates/cpui-render/src/draw/canvas.rs#L1132-L1168) is not the current goal.
3. **SDL3 presenter integration.** Keep SDL under the `MediaSurface` boundary and test the same prepared still and timed frames on software and D3D11. The probe covers representative RGBA8 and NV12 input. It does not establish high-bit-depth fidelity, video scheduling, audio, wide-gamut or HDR output. Keep the CPUI painter available for fallback.

## Memory, cancellation and saving

- Keep existing per-file, per-frame and pixel limits. Separately budget live allocations across the previous view, incoming decode, display cache, scratch space and export. Count shared storage once. Provider scratch estimates guide admission and cannot enforce a process memory cap on native code.
- Key decoded coverage by source generation, provider and decode settings. Include edit revision, region, physical size, quality and target color in derived keys. Evict stale views and reproducible pixels first. Never evict pinned data or the only copy of unsaved work. Recycle buffers only after the last reader releases them.
- Reuse the [latest-request queue](concurrency.md#resident-image-tasks) for replaceable view work. Keep one active and one replaceable pending request per queue. Propagate cancellation to the session. Keep thread-affine sessions on a dedicated owning worker or open and close within one job. Serialized jobs alone do not guarantee thread affinity.
- When the save dialog opens, pin a snapshot of the source, provider settings and edits. Hold a stable read source or verify identity and revision on deferred reads. Fail safely if the source changed. Preserve unsaved work. Keep confirmed exports on the acknowledged save path through shutdown, independent of navigation.

## Migration and acceptance

| Increment | Evidence required before moving on |
| --- | --- |
| 1. Separate document and view | Use a fake provider to prove metadata needs no pixel decode, a fitted result commits navigation without a full frame, and a failed open preserves the previous view. Verify crop coordinates and the information sheet at multiple scales. |
| 2. Register built-ins and defer work | Count provider calls for fit → idle → zoom → export. An eligible 8K JPEG must have zero full decodes through idle. Reject a cached full-size embedded preview for export. Cover a full-only PNG, wrong extensions, cancelled pans, unsupported regions, short planes and over-budget requests. |
| 3. Move color handling to consumers | Test tagged RGB16, untagged Gray8, invalid profiles and alpha edges. Compare converted colors against known samples. Verify source bytes, exported pixels and output tags separately. Save while navigating and test source replacement. |
| 4. Compare presentation paths | Repeat the [Release comparison](performance.md#still-image-codec-comparison) for JPEG, Gray8 and RGBA PNG. Report time to first accepted view, first 100% detail, idle and peak private bytes, switching peak, repaint cost and memory after close. Compare direct input with the same quality and coverage using the [presentation criteria](media-surface.md#delivery-and-acceptance). |

Use [workspace, GUI and desktop checks](testing.md) for implementation changes. Keep native ABI validation and RAW fixtures in the [plugin delivery plan](media-plugins.md#delivery-and-verification). No new SDK, renderer dependency or settings screen is required for the first increment.
