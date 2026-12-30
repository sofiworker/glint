# Concurrency and shutdown

## Assign work explicitly

- Keep input, layout, and short state updates on the CPUI main thread. Move file I/O, decoding, encoding, and expensive pixel operations to workers. Send results as messages and use a `Waker` to wake the UI. Avoid polling empty queues.
- Define each long-lived task's owner, capacity, overload policy, cancellation signal, and stop condition. Budget for both item count and size. Control messages must still get through when the data queue is full.
- Lock only the shared state needed for the operation. Take a snapshot and release the lock before system calls, callbacks, blocking I/O, or `await`. Never block the UI thread waiting for work that needs the UI event loop.

## Resident image tasks

[Desktop](../../crates/glint-app/src/desktop.rs) owns the [task module](../../crates/glint-app/src/task.rs) and the [image loader](../../crates/glint-app/src/loader.rs). The first request starts a Tokio runtime with one scheduler thread and at most one blocking thread. The scheduler sleeps on `Notify`. Image decoding, directory scans, PNG conversion and rotation run on `spawn_blocking`.

`Latest` accepts one active operation and one replaceable pending input. Each request gets a fresh `oneshot` channel. Replacing the receiver invalidates the old result even if it has already arrived. The worker publishes the result before waking CPUI and can proceed to the next request without a UI round trip. The event loop checks the current receiver without waiting. No timer drives the queue.

Folder navigation accumulates signed steps from the last committed photo. One natural-sorted filename index per viewer is reused while the folder modification stamp matches. The index budgets 16 MiB for names and entries. Scans check cancellation between entries. A separate one-shot preview channel belongs to the active request. A preview can change the display while the original remains the navigation and rollback point. Only the full decode enables edits and export.

Display filtering has its own `Latest` slot on the same runtime. Video playback owns a separate bounded worker because decoder reads and timestamp waits must not occupy the single image blocking slot. Results must match the current source allocation and requested physical size and visible region. Closing the viewer drops both receivers, the index and pending inputs. The decoder checks cancellation on input reads and between stages. Color conversion checks between blocks and the media filter checks between rows. Buffered codec operations, EXIF transforms, CPUI filters and rotations can finish in the background. Their results cannot reach a reopened viewer. On process exit, drop the loader before the runtime. The runtime gives blocking work up to two seconds to finish. A stalled system call can outlive this wait. Reserve this policy for disposable work. Saving, exporting and recording require explicit completion and shutdown handling.

[Screenshot selection](screenshot-capture.md) has its own `Single` slot on the same runtime. Freezing, selecting and composing are mutually exclusive. A repeated trigger is ignored during the operation. The overlays share immutable frozen frames with the worker. Output takes a snapshot of the visible commands, shares stroke and label storage, and suspends editing until the result arrives. A recoverable error restores editing on the same frozen pixels. Cancelling the selection drops those frames. If the editor has unsaved work, it holds at most one completed selection until the user decides whether to replace the image. A new capture request focuses that prompt. Quit may discard a pending freeze or editor handoff. A confirmed screenshot clipboard write or PNG save must finish before exit, even when confirmed in the same update. A write failure cancels the pending exit. Copy prepares both clipboard formats and performs the native write on the worker. A long-running image job or confirmed export can delay the initial read.

[Recording](screen-recording.md) uses a dedicated thread, a two-slot command channel and a two-slot acknowledgement channel. The UI allows one outstanding pause or resume plus a terminal stop. No frame crosses these channels. During pause the worker releases capture and blocks on a command. During shutdown it finalizes the MP4 and reports publication before the app exits. A failure or recovery file keeps the controls available. The normal worker join follows the result. Unexpected teardown drops the sender and joins the worker.

PNG export uses `Single` on the same runtime. The [save dialog](../../crates/glint-ui/src/viewer/export.rs) holds an immutable snapshot from the moment it opens. One confirmed write occupies the slot until the desktop consumes its result. A second submission receives a busy error. Navigation can queue independently. A normal close or quit waits for the write without blocking the event loop. Failure cancels the pending exit and brings the viewer forward. A stalled destination can delay exit.

Run `cargo test --locked -p glint-app task::tests` to verify replacement, cancellation, recovery and shutdown. See the [desktop measurements](performance.md#background-task-comparison) for the Release comparison.

## Overload behavior

| Data | Policy |
| --- | --- |
| Preview frames | Coalesce stale frames and keep the newest drawable frame. |
| Recorded audio and video | The current video path retains one newest due frame, drops obsolete frames, waits on timestamps, restarts on seek, reports session-local submitted/delivered/coalesced counters and reports cancellation. If the SDL target fails, `MediaSurface` retains only the most-recent validated YUV frame for paint-time conversion, plus one RGBA8 recovery buffer, and drops both on detach. Audio and long-run synchronization are still separate work. |
| Save, export, and stop commands | Acknowledge acceptance, busy status, cancellation, or failure. Never silently drop a command. |

## Shutdown and reentrancy

Stop accepting work, signal producers to stop, unregister callbacks, and wait for in-flight access to finish. Drain or discard queued work according to the user's save or cancel decision. Finalize encoders, close files, and release resources on their owning threads. Report the outcome before ending the session.

Use session identifiers to reject late callbacks so a previous export cannot overwrite the state of a new task. Test cancellation with a full queue, repeated stops, reopening after close, and device removal during an operation.

See [`M-YIELD-POINTS`](../references/microsoft/guidelines.md#M-YIELD-POINTS), [`M-AVOID-STATICS`](../references/microsoft/guidelines.md#M-AVOID-STATICS), [`C-DTOR-BLOCK`](https://rust-lang.github.io/api-guidelines/dependability.html#c-dtor-block), and [CPUI desktop integration](https://cpui.io/guides/desktop/).

[Development standards](README.md) · [References](../references/README.md)
