# Concurrency and shutdown

## Assign work explicitly

- Keep input, layout, and short state updates on the CPUI main thread. Move file I/O, decoding, encoding, and expensive pixel operations to workers. Send results as messages and use a `Waker` to wake the UI. Avoid polling empty queues.
- Define each long-lived task's owner, capacity, overload policy, cancellation signal, and stop condition. Budget for both item count and size. Control messages must still get through when the data queue is full.
- Lock only the shared state needed for the operation. Take a snapshot and release the lock before system calls, callbacks, blocking I/O, or `await`. Never block the UI thread waiting for work that needs the UI event loop.

## Overload behavior

| Data | Policy |
| --- | --- |
| Preview frames | Coalesce stale frames and keep the newest drawable frame. |
| Recorded audio and video | Define timestamp handling, dropped-frame accounting, and synchronization. Notify the user if overload persists. |
| Save, export, and stop commands | Acknowledge acceptance, busy status, cancellation, or failure. Never silently drop a command. |

## Shutdown and reentrancy

Stop accepting work, signal producers to stop, unregister callbacks, and wait for in-flight access to finish. Drain or discard queued work according to the user's save or cancel decision. Finalize encoders, close files, and release resources on their owning threads. Report the outcome before ending the session.

Use session identifiers to reject late callbacks so a previous export cannot overwrite the state of a new task. Test cancellation with a full queue, repeated stops, reopening after close, and device removal during an operation.

See [`M-YIELD-POINTS`](../references/microsoft/guidelines.md#M-YIELD-POINTS), [`M-AVOID-STATICS`](../references/microsoft/guidelines.md#M-AVOID-STATICS), [`C-DTOR-BLOCK`](https://rust-lang.github.io/api-guidelines/dependability.html#c-dtor-block), and [CPUI desktop integration](https://cpui.io/guides/desktop/).

[Development standards](README.md) · [References](../references/README.md)
