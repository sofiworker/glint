# Screenshot capture and selection

On Windows, press **Alt+A** while Glint is running. Click a highlighted window or drag a rectangle on the frozen desktop. Annotate the region, then open the editor, copy the result or save a PNG. Right-click or **Escape** discards an active drawing or text draft first. With no draft, either cancels the selection. **Cancel screenshot** or closing a selection window cancels the session before output begins. This flow uses Glint's own windows without a system capture picker.

## Entry points and ownership

- [Desktop](../../crates/glint-app/src/desktop.rs) registers the shortcut once in the resident instance. The tray menu, preferences action and `--screenshot` (including forwarded launches) use the same command. The shortcut is global while Glint runs. Registration failure removes the binding from both labels and leaves a localized notice in preferences. The manual actions remain available.
- The existing `cpui-desktop 0.4.3` Windows backend uses [RegisterHotKey](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-registerhotkey) with `MOD_NOREPEAT`. Its dedicated thread blocks in `GetMessageW` and wakes CPUI on delivery. Dropping the registration stops the message loop and unregisters the binding. There is no keyboard hook, polling loop or extra shortcut crate. See [idle cost](performance.md#global-shortcut-idle-cost) and [Glint process measurements](performance.md#resident-screenshot-measurements).
- [Session](../../crates/glint-app/src/screenshot.rs) uses one background job slot on the shared image runtime. It freezes all sources before opening any overlays. New screenshot commands during capture, selection or composition are ignored. A busy image worker can delay capture. Quit may discard a pending freeze or editor handoff. A confirmed copy or PNG save must finish before exit.
- [Selection](../../crates/glint-ui/src/screenshot.rs) shares one physical drag across borderless, topmost CPUI windows. The dimmed background, outline, resize handles, instructions, toolbar and pixel dimensions are UI only. Enter requires a nonempty, released selection. Cancellation releases the source frames without replacing the current media.
- On **Edit**, the worker copies the selected rows and flattens committed marks. On success the windows close and the desktop cancels stale file and playback work. The [viewer](../../crates/glint-ui/src/viewer.rs) takes ownership of the resulting RGBA8 frame and uses the existing image presentation and edit path. The default Windows build uses the SDL3 media surface. No image encoding, temporary file, automatic clipboard action or upload is involved. The viewer accepts the new image directly when the current media has no unsaved work.

## Window detection and selection

The capture worker collects [visible top-level window bounds](../../crates/glint-platform/src/windows/window_bounds.rs) once, immediately before the pixel reads. [EnumWindows](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-enumwindows) supplies candidates. Skip the shell, hidden, minimized, cloaked and transparent-style windows. Prefer the DWM extended frame bounds and use `GetWindowRect` if no compositor bounds are available. Retain up to 512 rectangles, without titles, handles or per-window images. A failed enumeration leaves manual selection available. Geometry and pixels are separate snapshots. A window moving between the two can appear offset.

The preview uses the first matching rectangle clipped to the bounds of its intersections with the active displays. An overlapping window remains visible in the captured pixels. Hovering cannot confirm a screenshot. A stationary click selects the preview. Once a drag starts, it stays manual even if the pointer returns to its origin.

| Input before drawing | Result |
| --- | --- |
| Drag inside | Move without changing size. Keep at least one pixel on a display. |
| Drag an edge or corner | Resize along one or both axes, keeping the opposite edge fixed and at least one pixel per side. |
| Arrow keys | Move by one physical pixel. |
| Shift and arrow keys | Move the right or bottom edge by one physical pixel. |
| Drag outside or choose **Reselect** | Start another selection on the same frozen image. |
| Tab and Enter | Invoke the focused toolbar button. Enter on the canvas accepts the released selection. |

[Hit testing and dragging](../../crates/glint-ui/src/screenshot/drag.rs) use signed physical coordinates. A six-logical-pixel hit target scales with the current monitor. Handles follow the actual selection edges, including across monitor boundaries. The one floating toolbar goes on the display with the largest selected pixel area. It prefers space below the selection, then above, then inside the display. When the bar must overlap the selection, an arrow moves it to the other side of the screen. Narrow screens use two or three rows. A drag hides the toolbar until release.

## Markup and direct output

The [toolbar](../../crates/glint-ui/src/screenshot/toolbar.rs) and [gesture handler](../../crates/glint-ui/src/screenshot/markup.rs) share the released physical rectangle. Selecting a drawing tool or having any committed marks locks the crop. This keeps redactions over the intended source pixels. Deselect the tool and undo all marks to move or resize the selection. Changing the area clears redo. **Reselect** is available after undoing all marks.

| Input | Effect |
| --- | --- |
| Rectangle or Arrow | Drag between the corners or from the tail to the tip. |
| Pen | Drag a stroke, or click for a dot. Strokes use three physical pixels. |
| Text | Click to place a single-line label on the originating screen. Enter or the check button commits the draft. While typing, the input owns text shortcuts. |
| Palette | Cycle through six ink colors. Committed marks keep their original color. |
| Mosaic | Drag an opaque mask including both pointer pixels. The last row and column of a screen are reachable. |
| Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | Undo or redo committed commands. Starting a new branch discards undone commands. |
| Edit, Enter on the canvas or double-click with the tool off | Hand a flattened frame to the viewer. Only this route can trigger the replacement prompt. |
| Copy or Ctrl+C | Publish the flattened selection as PNG and DIBV5. Wait for the Windows result before closing. |
| Save or Ctrl+S | Choose a new PNG destination. Cancelling the native file dialog keeps the selection. |
| Record region | For an unmarked selection on one display, choose a new MP4 and open the [recording bar](screen-recording.md). Live capture requires a separate Start action. |

[History](../../crates/glint-core/src/image/annotation.rs) holds up to 128 commands including redo. A stroke holds at most 2,048 points and a label holds up to 128 Unicode scalar values. A rejected command cannot evict a redaction. A draft is never output. Only the overlay that received the press advances a stroke, even beyond its window. No desktop images are stored per undo step.

The [preview and output painter](../../crates/glint-ui/src/screenshot/paint.rs) works in physical pixels, projecting to logical coordinates only for the current overlay. The opaque mosaic repeats 12-pixel blocks aligned to its origin. The pattern uses no samples from the covered content, including average colors. Marks are replayed in order. Check the coverage before publishing. Uncovered pixels and any marks added on top remain visible.

The [output worker](../../crates/glint-app/src/screenshot/output.rs) shares the frozen source frames and takes a snapshot of the visible commands. An unmarked selection skips the painter. Otherwise a reusable offscreen CPUI surface of at most 2,048 × 256 pixels paints the source and marks tile by tile into the owned crop. The tile buffer holds up to 2 MiB of pixels, with additional renderer and font storage. Only flattened pixels leave the session. The editor cannot undo individual marks. The encoder excludes original thumbnails, editable text and history from the PNG.

Copy and save use the same [streaming PNG encoder](../../crates/glint-media/src/encode.rs). The [Windows screenshot publisher](../../crates/glint-platform/src/windows/clipboard.rs) prepares movable, initialized PNG and bottom-up BGRA DIBV5 blocks before opening the clipboard. A message-only owner window and the clipboard guard stay on the same worker. Up to five open attempts use 10, 20, 40 and 80 ms backoffs, for 150 ms of scheduled waits. Failure to open leaves existing contents alone. Empty, publish both formats and close with checked Windows results. Ownership transfers per accepted format. These writes are not atomic. A late failure can leave one format installed after the previous contents have been cleared. Save uses [exclusive publication](../../crates/glint-platform/src/windows/export.rs) and never replaces a file. A recoverable failure restores the same selection and history. On success, both direct actions close the overlays and leave existing viewer state alone. See [worker shutdown](concurrency.md).

## Replacing an unsaved image

The viewer keeps the current photo and at most one composed screenshot while a CPUI alert is open. An unsaved screenshot, pasted image, unsaved edit or active crop requires an explicit choice. **Keep current** and Escape discard the new frame. **Replace** installs it. Another screenshot command focuses this decision. The full desktop frames have already been released. A successful PNG export clears the unsaved flag only when the exported frame is still current. A failed save or an older export completing after another edit leaves the flag set. This check applies to incoming screenshots. It does not introduce a general history or recovery mechanism for closing the viewer.

## Display topology

The [Windows query](../../crates/glint-platform/src/windows/display.rs) calls [QueryDisplayConfig](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-querydisplayconfig) for active paths with virtual-mode awareness. It retries on changing buffer sizes, bounds the table allocations, and falls back to the legacy flags if the system rejects the virtual-mode flag. A source key consists of adapter LUID and source ID. Paths without a source mode can share an adapter-local clone-group ID. The target count stays separate from the source count.

| Windows display setting | Selection behavior |
| --- | --- |
| PC screen only or second screen only | Freeze the one active desktop source. |
| Extend | One overlay per distinct source. The shared selection can cross displays. |
| Duplicate | One source can feed several targets. Show and copy that source once. |
| Extend with a duplicated pair | Treat the pair as one source and the other active desktops separately. |

`EnumDisplayMonitors`, `GetMonitorInfoW` and `GetDpiForMonitor` supply monitor bounds and effective scale. The monitor count must match the grouped source count. Known source rectangles must match distinct monitor rectangles. If a clone group has no mode rectangle, the remaining monitors still contribute their bounds once each. Reject mismatched or overlapping geometry. Compare source and monitor snapshots after freezing and before composing. CPUI's cached monitor list is invalidated on screen changes. A changed layout cancels the selection. A failed query or composition reports a local error without publishing partial pixels.

[DesktopRect](../../crates/glint-core/src/image/desktop.rs) uses signed physical coordinates and exclusive right and bottom edges. The primary origin is (0, 0). Other displays may be to its left or above it. Placement mirrors CPUI 0.4.3's adjacent-screen layout from the primary outward. During Windows mouse capture the owning window receives pointer movements beyond its own bounds. Multiply its local coordinates by its scale and add its physical origin, then round to the nearest pixel. Only the initial press must lie inside the originating display. A drag ending on a second display keeps the original window's coordinate system. Recheck this behavior when upgrading CPUI or winit.

## Pixel and resource limits

The [GDI reader](../../crates/glint-platform/src/windows/desktop_capture.rs) uses `BitBlt` with `SRCCOPY | CAPTUREBLT` followed by a top-down 32-bit `GetDIBits` read. Each read restores the prior bitmap and releases its resources on the calling thread. Conversion swaps B and R in place and forces unused alpha bytes to 255. The support status in preferences is a separate Windows Graphics Capture query. It cannot predict GDI success.

The sum of frozen sources and the output each have a separate limit of 33,554,432 pixels (128 MiB of RGBA8). The two buffers together can reach 256 MiB. Native bitmaps, CPUI surfaces, fonts, clipboard buffers, any existing viewer and its caches are additional. A one-screen crop reuses the editor's row copy. A cross-screen crop copies intersections without resampling and fills gaps with opaque black. Sources are captured sequentially, so moving content can differ in time at a seam. The output is 8-bit with assumed sRGB. HDR fidelity, protected content and remote sessions are unverified.

## Verification

Windows 11 build 26300, x64 MSVC, one 1920 × 1080 source at (0, 0), 96 DPI, one target. The metadata-only diagnostic reported a matching 8,294,400-byte RGBA8 frame. The desktop suite verified Escape and right-click cancellation, then triggered Alt+A from a solid-color test window with Glint in the tray. After the window was removed, a click selected its frozen 320 × 240 bounds. The suite clicked **Reselect**, drew a 40 × 40 region, moved it, resized a corner to 48 × 48 and masked a corner. Undo and redo restored the original and masked colors respectively. The driver cancelled the native save dialog and clicked **Edit**. The viewer showed the masked corner and unchanged center. Two 56 × 56 selections with Enter exercised both replacement choices. The viewer kept the original 48 × 48 dimensions on cancellation and changed to 56 × 56 on replacement. It retained the fixture color, RGBA8 format and opaque alpha. The suite also checked shortcut conflict fallback and window-close cancellation. No real desktop pixels were persisted. See [desktop test scope](testing.md#desktop-end-to-end-tests).

Default Debug, default Release and image-only Debug runs of the desktop selection scenario passed on this host. See [markup and save-dialog resource measurements](performance.md#selection-markup-and-native-save-dialog).

The [synthetic tests](../../crates/glint-app/src/screenshot/output.rs) compare editor pixels with the decoded clipboard payload and the saved PNG, inspect chunks and exercise conflicts. They verify that different sources and covered labels yield identical redacted bytes. A 2,080 × 280 fixture checks both tile boundaries. [UI tests](../../crates/glint-ui/src/screenshot/tests.rs) cover a simulated mask spanning a 125% display with a negative origin and a 150% neighbor. The desktop suite leaves the system clipboard untouched. On this Windows host, the opt-in clipboard contention test held it open on one thread, exhausted a second thread's retries, checked the unchanged sequence number while held, then verified successful reopening after release. It never read, cleared or published clipboard data. Separate native buffer tests check PNG and DIBV5 layout. See [the verification commands](testing.md#screenshot-clipboard-and-recording-checks).

In an earlier Release check before the markup toolbar, three consecutive 48 × 48 drags over the synthetic patch used a 40 ms hold before movement, a 100 ms hold at the destination and a cursor restore 32 ms after release. All three returned the expected dimensions. A physical double-click inside the last selection opened the editor with the expected center color and format. This is a single-display smoke test. CPUI samples the latest pointer position per frame, so delays can still affect very fast gestures. A Debug driver run under build load observed this when it restored the cursor before the release had been processed. The repeatable suite waits for a visible response to each gesture. See [resource measurements](performance.md#selection-with-window-previews-and-resize-handles).

Run these commands from the repository root. The topology command only reads display metadata. The capture command and desktop tests read visible screen pixels into memory.

```powershell
cargo run --locked -p glint-platform --example display_topology
cargo run --locked -p glint-platform --example desktop_capture
cargo test --locked -p glint-app -p glint-ui screenshot
./scripts/test-local.ps1
./e2e/run.ps1 -Release
./e2e/run.ps1 -NoDefaultFeatures
```

## Implementation TODO

- [x] Register Alt+A, expose manual entry points, and measure idle cost.
- [x] Group mirrored paths, resolve physical bounds, and reject inconsistent layouts.
- [x] Freeze all sources, open shared selection windows and compose the result on a worker.
- [x] Verify reverse and out-of-window drags, mask and seam pixels, empty selection, DPI changes and memory limits with synthetic inputs. Run offscreen selection at 100%, 125% and 150%.
- [x] Highlight visible window bounds and allow either a click or a free drag without a picker.
- [x] Add selection movement, eight resize targets, single-pixel keyboard adjustment, a shared toolbar, double-click and right-click.
- [x] Protect unsaved images and active crops when accepting a new screenshot. Verify current, failed and stale exports.
- [x] Verify shortcut activation, cancellation, conflict fallback, frozen test color and editor handoff on a real single-display Windows desktop.
- [x] Add rectangle, arrow, pen, text, mosaic, ink color, undo and redo to the frozen selection. Verify draft isolation, crop locking and toolbar relocation.
- [x] Flatten all three output paths and verify saved and copied PNG data with synthetic inputs. Exercise dialog cancellation, retry and duplicate names.
- [x] Check a mask, undo, redo, native save cancellation and the masked editor handoff on a Windows desktop.
- [x] Acknowledge native Windows writes, retry transient contention and preserve markup on failure. Check buffers, real lock contention and reopening without changing clipboard contents.
- [x] Pass a validated, unmarked area to the separate [recording workflow and TODO](screen-recording.md#implementation-todo).
- [ ] Verify actual PNG and DIBV5 delivery and pasting in other applications on a disposable Windows desktop.
- [ ] Check CJK input method composition and high-DPI label placement with real input.
- [ ] On extended displays of different scales, drag in both directions across a seam, including a rotated monitor at negative coordinates. Check source colors and physical dimensions with a known test grid.
- [ ] On duplicated and mixed duplicated/extended displays, compare target counts, visible overlays and output pixels. Confirm no repeated image.
- [ ] With the selection open, disconnect or rotate a display or change scale. Confirm the stale selection cannot reach the viewer and retry on the new layout.
- [ ] Verify HDR, Remote Desktop, screen lock and resume, and long-running resource stability on suitable machines.

[Platform integration](platform.md) · [CPUI integration](../cpui.md) · [Testing and CI](testing.md)
