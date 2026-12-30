# Platform integration and native media

Windows x64 MSVC is the primary target. Keep macOS and Linux in separate placeholder modules with explicit unsupported results. Isolate implementations using target dependencies and `cfg`. Report each platform's test results separately.

## Windows API selection

| Operation | Preferred APIs | Verify |
| --- | --- | --- |
| One-shot desktop screenshot | GDI BitBlt and GetDIBits, QueryDisplayConfig, EnumWindows and DWM | Physical bounds, clone groups, DPI, optional window snapping, selection, cancellation and release |
| Screenshot clipboard | Message-only window, OpenClipboard, SetClipboardData, PNG and CF_DIBV5 | Contention, partial writes, memory ownership and retry |
| Fixed-region recording | Windows Graphics Capture, D3D11, DXGI, Media Foundation Sink Writer | Display identity, control exclusion, texture lifetime, pause, H.264 MP4 finalization and conflicts |
| PNG file publication | Exclusive sibling creation and MoveFileW | Conflicts, write errors, cleanup and the original file |
| Audio capture | WASAPI | Silence, device switching, format negotiation, timestamps |
| Video decoder fallback | Media Foundation Source Reader | Installed codec availability, NV12 plane layout, seek accuracy, synchronization, cancellation |

The [Windows Graphics Capture probe](../../crates/glint-platform/src/windows/capture.rs) only queries support. The [screenshot path](screenshot-capture.md) independently uses GDI for one frozen read per source. A worker crops the pixels and flattens any annotations on the CPU. It requires no chooser, frame pool, new crate or device context shared with the viewer. It incurs CPU readback and an 8-bit channel conversion. The [live recorder](screen-recording.md) has an independent capture device and encoder. HDR remains unverified. The [media crate](../../crates/glint-media/src/lib.rs) implements still image decoding and PNG encoding in portable Rust to preserve editable sample layouts and keep codec tests independent of platform APIs. The [Windows publisher](../../crates/glint-platform/src/windows/export.rs) opens a new sibling with exclusive access, finishes the PNG stream, flushes and closes the file, then calls [MoveFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefilew) without replacement. Before introducing another backend, document the capability gap, activation conditions, performance cost and licensing impact.

Glint now evaluates the OxideAV pure-Rust decoder first and uses Media Foundation as a Windows system fallback before the first frame is delivered. The worker validates NV12 geometry, integer display apertures and timestamps before passing owned frames to SDL. Hidden rows still count toward the offset of the chroma plane. Media Foundation and optional codec availability remains machine-dependent. See the [decoder feasibility matrix](media-plugins.md#video-decoder-provider-feasibility).

### PNG export verification

For the information and flip controls, use a transparent 641 × 401 PNG with four different corner colors. On the Windows configuration below, UI Automation opened the information sheet and verified its dimensions, transparency and file size labels. Applying both flips from the menu and saving a new PNG reversed all four corners, including the semi-transparent pixel. The source SHA-256 stayed unchanged. The clipboard test uses an in-memory PNG round trip without changing the system clipboard.

On Windows 11 build 26300, Rust 1.101.0 x64 MSVC and CPUI 0.4.3, build with `cargo build --workspace --release --locked`. Open a synthetic 7680 × 4320 PNG, rotate left and use **Save PNG copy**. Send `--quit` while the sibling temporary file exists. The process exited successfully after writing a readable 4320 × 7680 PNG. Closing just the viewer during export returned to the tray. The source SHA-256 stayed unchanged.

In a separate run, creating the destination during encoding and requesting quit preserved that file, removed the temporary file and left the viewer open with a conflict message. Six fresh launches exposed zoom controls and accepted the first rotate action through Windows UI Automation. Run `cargo test --workspace --release --locked --lib rotated_png` for pixel and alpha comparisons across strips. Network drives, disk exhaustion, forced process termination and other operating systems remain untested.

## Integration checks

- Verify COM or WinRT initialization on each relevant thread, the object's threading model, and cleanup obligations. Check the specific API's agility or marshaling requirements before transferring objects between threads.
- Desktop coordinates can be negative. Specify where conversions occur between physical screen pixels, logical window coordinates, and source image pixels. Document scaling and rounding. Clip coordinates before converting them to unsigned indices.
- Distinguish system support, authorization, individual call success, and end-to-end output. Record separate environments and results for mixed-DPI displays, HDR, Remote Desktop, and resume after screen lock.

See [`M-FFI-TRANSLATES`](../references/microsoft/guidelines.md#M-FFI-TRANSLATES), [`M-MOCKABLE-SYSCALLS`](../references/microsoft/guidelines.md#M-MOCKABLE-SYSCALLS), and [Windows COM single-threaded apartments](https://learn.microsoft.com/en-us/windows/win32/com/single-threaded-apartments).

[Development standards](README.md) · [References](../references/README.md)
