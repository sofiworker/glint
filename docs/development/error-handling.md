# Error handling and privacy

## Preserve distinct outcomes

The platform layer preserves the result of [screen_capture_supported](../../crates/glint-platform/src/windows/capture.rs). The application decides how to present it.

| Result | Meaning | Application response |
| --- | --- | --- |
| `Ok(true)` | The system reports support. | Indicate support. Handle permission and device failures when starting capture. |
| `Ok(false)` | The system explicitly reports no support. | Explain that capture is unavailable. |
| `Err(error)` | The query failed or the backend is missing. | Preserve the cause and distinguish an unimplemented backend from a failed query. |

Avoid `screen_capture_supported().unwrap_or(false)` because it hides query failures. Use `.ok()` only after handling the error and when the caller needs only the presence or absence of a value.

## Recoverable failures

Give file conflicts, full disks, denied permissions, device changes, and cancellation explicit outcomes. Preserve originals and unsaved edits. Write exports to temporary files and replace the destination only after finalization succeeds. Explain when users can retry, save elsewhere, or cancel.

Libraries should return errors callers can classify and preserve the underlying error chain. The application provides localized messages. Limit logs to operations, error categories, necessary system error codes, and anonymous counts. Exclude pixels, clipboard contents, full file paths, annotation text, and debug output that might contain them.

## Panics

The [Release profile](../../Cargo.toml) sets `panic = "abort"`. Recovery cannot rely on stack unwinding, destructors, or `catch_unwind`. Use `expect` only for proven invariants and explain why they hold. Tests may use `unwrap` for explicit success conditions. Assert the expected error on failure paths.

Related rules include [`C-GOOD-ERR`](https://rust-lang.github.io/api-guidelines/interoperability.html#c-good-err), [`C-DTOR-FAIL`](https://rust-lang.github.io/api-guidelines/dependability.html#c-dtor-fail), [`M-PANIC-IS-STOP`](../references/microsoft/guidelines.md#M-PANIC-IS-STOP), and [`M-PANIC-MESSAGE`](../references/microsoft/guidelines.md#M-PANIC-MESSAGE).

[Development standards](README.md) · [References](../references/README.md)
