# Platform integration and native media

Windows x64 MSVC is the primary target. Keep macOS and Linux in separate placeholder modules with explicit unsupported results. Isolate implementations using target dependencies and `cfg`. Report each platform's test results separately.

## Windows API selection

| Operation | Preferred APIs | Verify |
| --- | --- | --- |
| Screen and window capture | Windows Graphics Capture, D3D11, DXGI | Availability, window closure, resize, device loss, texture lifetime |
| Image I/O | Windows Imaging Component (WIC) | Formats, orientation, transparency, color, corrupt input |
| Audio capture | WASAPI | Silence, device switching, format negotiation, timestamps |
| Codecs and playback | Media Foundation, MediaPlayer | Codec availability, seek accuracy, synchronization, cancellation, file finalization |

The [capture backend](../../crates/glint-platform/src/windows/capture.rs) currently only queries support. The [image backend](../../crates/glint-platform/src/windows/imaging.rs) decodes PNG, JPEG and BMP. Unrotated JPEGs of at least four million pixels that fit at half size or smaller can first use a WIC Fant scaler on the source frame. Other orientations follow the full EXIF path. Editing always uses the full frame. Its [PNG writer](../../crates/glint-platform/src/windows/imaging/export.rs) converts whole rows to straight BGRA in strips, commits the WIC frame, encoder and stream, then closes all interfaces before publishing the file. Use [exclusive creation](https://learn.microsoft.com/en-us/windows/win32/api/shlwapi/nf-shlwapi-shcreatestreamonfileex) for the temporary file and [MoveFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefilew) for the final name. Before introducing a fallback, document the native capability gap, activation conditions, performance cost, and licensing impact.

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
