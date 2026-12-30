# Region recording

On Windows, use **Alt+A** or a manual [screenshot entry point](screenshot-capture.md#entry-points-and-ownership). Select an unmarked area on one display, choose **Record region** and select a new MP4 name. The [recording bar](../../crates/glint-ui/src/recording.rs) shows the padded output dimensions and the file name. **Start** begins silent live capture. **Cancel** and Escape in the ready state dismiss setup without creating a file. The application never starts recording through a forwarded process command alone.

## What gets recorded

- A click on a highlighted window selects a fixed physical rectangle. It follows neither movement nor resizing. Any visible content inside the rectangle can appear in the recording. A single monitor can be selected in full. Cross-display rectangles remain available for screenshots.
- The file dialog belongs to the frozen selection. Cancelling it keeps that selection. A conflicting name detected at this point allows retry. The application rechecks the display snapshot and releases all screenshot overlays before opening the recording bar. No frozen image or annotation list reaches the encoder. An active drawing tool or committed annotation disables recording. Screenshot masks cannot protect moving content.
- Glint requests [capture exclusion](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity) for the local, top-level control window. An error prevents Start. The flag affects compatible Windows capture APIs and is not a confidentiality guarantee. Older Windows versions can show a blank rectangle. Other windows and notifications are not excluded.
- [Geometry validation](../../crates/glint-media/src/video.rs) requires both sides in the range 64 to 4096 pixels and an even output within 4096 × 2160 total pixels. A source monitor may cover at most 33,554,432 pixels. A single zero-filled right column or bottom row rounds up an odd extent. The GPU readback box never expands outside the selection. Codec support for a particular size and rate is system-dependent.

## Capture and encoding

The [application session](../../crates/glint-app/src/recording.rs) owns the controls and one worker. The [recording loop](../../crates/glint-platform/src/windows/recording.rs) initializes WinRT and Media Foundation on that thread. It checks the active display sources on start and resume. The [Windows Graphics Capture source](../../crates/glint-platform/src/windows/recording/source.rs) creates a monitor item directly. No system source picker or keyboard hook is involved. It verifies monitor geometry, item and texture sizes, sample count and BGRA8 format. A closed item or changed geometry interrupts capture. The callback holds only a shared flag and is detached before closing the session.

The recorder creates its own D3D11 device, trying hardware and then WARP. This is independent of SDL presentation and does not implement integrated versus discrete GPU selection. A free-threaded pool has two monitor-sized buffers. The worker takes at most two frames per iteration and uses the newest. One crop-sized staging texture receives the selected box. After mapping, Glint copies only initialized row bytes to a reusable BGRA buffer and unmaps before encoding. This is an SDR CPU readback path. Hardware encoding and zero-copy conversion are unverified.

The [Media Foundation sink](../../crates/glint-platform/src/windows/recording/mp4.rs) accepts RGB32 and requests progressive H.264 video in MP4. The nominal cadence is 30 frames per second. The worker waits on commands between capture deadlines, with up to five seconds for the first frame on start or resume. A static desktop can reuse the last image. A late capture leaves a time gap without an application queue of stale frames. Active time is rounded to the nearest 30 Hz slot and every submitted frame receives at least one slot. One pending sample lets the next timestamp or stop establish its duration in 100 ns units. Under load the system encoder can alter output cadence. No frame-rate guarantee is made.

## Pause, completion and failure

The two command slots hold one transition plus Stop. Two reply slots hold one state acknowledgement and one completion. The UI disables another pause or resume until the worker acknowledges the first. Pause closes the capture session and waits for a command. Resume requires a fresh first frame. The paused interval stays out of the media clock. Stop, channel disconnection and normal application shutdown all request finalization. Closing the active bar requests Stop. A pending quit waits for the result. Repeating Alt+A focuses the bar.

Glint opens an exclusive sibling named `Glint-part-<GUID>.mp4`. A failure before the first frame attempts to remove it. If capture later fails, Glint tries to finish the usable prefix and reports the interruption. A failed encode or finalization cannot guarantee recovery. After successful finalization, the sink releases its stream before a non-replacing move to the requested path. If publication fails, the completed sibling remains available. The bar shows the actual name and exposes the path on hover. A crash or failed cleanup can leave a temporary file. See [privacy](../privacy.md).

The default Windows build offers **Play** when the viewer is closed, protecting an existing editing session. It uses the same decoder selection and SDL3 software presentation as opening a local file. The [system decoder](../../crates/glint-platform/src/windows/video.rs) respects the display aperture after media type renegotiation. It still locates NV12 chroma after all coded luma rows. The build without default features can record but has no integrated playback.

## Verification

Windows 11 build 26300, x64 MSVC, one 1920 × 1080 display at 96 DPI. See [test commands and scope](testing.md#screenshot-clipboard-and-recording-checks).

| Check | Observed result |
| --- | --- |
| Desktop setup | Default Debug, Debug without default features and default Release passed. The Windows driver selected a region, accepted an MP4 path, checked that only the ready bar remained, then cancelled. No output or temporary recording was created. |
| Live capture in memory | Two consecutive sessions read a 319 × 179 crop with a zero right column and bottom row in the 320 × 180 buffer. |
| Exclusion in memory | A 128 × 96 patch matched the foreground test window before exclusion and the background window after exclusion. The colors came from each fixture's client area. |
| MP4 and system decoder | A 320 × 180, 30-frame clip renegotiated a 320 × 192 coded surface. All 30 frames reached SDL at 320 × 180 with the expected top and bottom colors. |
| Recording clock and application playback | A 640 × 360 moving color fixture submitted 90 frames with one 300 ms pause. The MP4 sample table contained 90 frames in 3.000 seconds. The application's normal decode path and SDL verified all 90 positions and colors. |
| Failure handling | Synthetic tests cover failure before the first frame, interruption after a valid frame, a destination created during capture, stop during a pending pause and a recoverable sibling. |

These checks intentionally separate in-memory desktop capture from persisted synthetic video. No real desktop recording was saved during verification.

## Implementation TODO

- [x] Reuse selection and validate a fixed area, a new file and explicit Start.
- [x] Implement the Windows source, control exclusion, pause, resume, stop, interruption and silent MP4 publication.
- [x] Check the native buffer boundary, exclusion, timestamp regression and synthetic playback. Keep the desktop suite free of persisted desktop pixels.
- [ ] On a disposable desktop exercise the actual controls from Start through Play, including quit during recording, control overlap, disk exhaustion, lock and resume.
- [ ] Measure sustained 1080p and 4K capture, frame drops, memory peaks and finalization latency. Exercise rotated, mixed-DPI and mirrored displays and device loss.
- [ ] Add opt-in system audio and microphone capture, audio/video synchronization and mute controls.
- [ ] Add simple clip trimming and export without overwriting the source.

[Development standards](README.md) · [Screenshot selection](screenshot-capture.md) · [Testing and CI](testing.md)
