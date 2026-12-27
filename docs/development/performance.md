# Performance and resource budgets

## Estimate before measuring

A tightly packed 3840 × 2160 BGRA8 frame takes 33,177,600 bytes, about 31.64 MiB. Three full copies take about 94.92 MiB before row padding, textures, and encoder buffers. Include peak CPU and GPU memory when sizing queues.

- Pass textures through native media pipelines or reuse buffers. Document why readback is necessary and how often it occurs. Wait for consumers to finish reading before returning a buffer to its pool.
- Keep the source image separate from edit commands. Update only affected regions during a drag. Prefer commands or local deltas for undo. Define capacity and eviction policies for full-image snapshots.
- Redraw static views on demand. Avoid repeated icon decoding, full-image scaling, or per-frame log formatting for status updates.

## What to measure

| Scenario | Record |
| --- | --- |
| Idle tray and repeated panel open/close cycles | Observation time, CPU usage, private memory, handle count, and changes after closing the window |
| Capture and editing | Resolution, scaling, first-frame latency, interaction latency distribution, and full-frame copy count |
| Recording and export | Frame rate, duration, audio/video drift, dropped frames, peak queue depth, and whether the final file plays |

Compare Release builds on the same Windows machine with identical inputs. Record hardware, OS, displays, sampling tools, sample size, and reproduction steps. Mark unimplemented paths as untested. Optimize measured hot spots. Justify allocator changes, CPU specialization, and new parallelism frameworks with separate compatibility and performance evidence.

Related rules include [`M-HOTPATH`](../references/microsoft/guidelines.md#M-HOTPATH), [`M-MEM-REUSE`](../references/microsoft/guidelines.md#M-MEM-REUSE), [`M-INITIAL-CAPACITY`](../references/microsoft/guidelines.md#M-INITIAL-CAPACITY), and [`M-LOG-OVERHEAD`](../references/microsoft/guidelines.md#M-LOG-OVERHEAD).

[Development standards](README.md) · [References](../references/README.md)
