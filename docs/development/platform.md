# Platform integration and native media

Windows x64 MSVC is the primary target. Keep macOS and Linux in separate placeholder modules with explicit unsupported results. Isolate implementations using target dependencies and `cfg`. Report each platform's test results separately.

## Windows API selection

| Operation | Preferred APIs | Verify |
| --- | --- | --- |
| Screen and window capture | Windows Graphics Capture, D3D11, DXGI | Availability, window closure, resize, device loss, texture lifetime |
| Image I/O | Windows Imaging Component (WIC) | Formats, orientation, transparency, color, corrupt input |
| Audio capture | WASAPI | Silence, device switching, format negotiation, timestamps |
| Codecs and playback | Media Foundation, MediaPlayer | Codec availability, seek accuracy, synchronization, cancellation, file finalization |

These are design and acceptance criteria. The current [Windows backend](../../crates/glint-platform/src/windows/capture.rs) only queries screen capture support. Before introducing a fallback, document the native capability gap, activation conditions, performance cost, and licensing impact.

## Integration checks

- Verify COM or WinRT initialization on each relevant thread, the object's threading model, and cleanup obligations. Check the specific API's agility or marshaling requirements before transferring objects between threads.
- Desktop coordinates can be negative. Specify where conversions occur between physical screen pixels, logical window coordinates, and source image pixels. Document scaling and rounding. Clip coordinates before converting them to unsigned indices.
- Distinguish system support, authorization, individual call success, and end-to-end output. Record separate environments and results for mixed-DPI displays, HDR, Remote Desktop, and resume after screen lock.

See [`M-FFI-TRANSLATES`](../references/microsoft/guidelines.md#M-FFI-TRANSLATES), [`M-MOCKABLE-SYSCALLS`](../references/microsoft/guidelines.md#M-MOCKABLE-SYSCALLS), and [Windows COM single-threaded apartments](https://learn.microsoft.com/en-us/windows/win32/com/single-threaded-apartments).

[Development standards](README.md) · [References](../references/README.md)
