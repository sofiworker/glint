# Safety and FFI

## Native interfaces

Keep `#![forbid(unsafe_code)]` in the application, UI, and core crates. Prefer safe methods from platform bindings. Isolate necessary unsafe operations in target-specific modules of [glint-platform](../../crates/glint-platform/src/) behind safe APIs.

- Place a `// SAFETY:` comment before every `unsafe` block and `unsafe impl`. Explain which checks establish pointer validity, lengths, alignment, resource lifetimes, concurrent access, and thread affinity as applicable. A claim that the operation is safe gives reviewers no evidence.
- Use the smallest explicit `unsafe` block even inside an `unsafe fn`. Document caller obligations under `# Safety` for public unsafe functions.
- Distinguish borrowed and owned handles. Only the owner closes a handle. Unregister callbacks and wait for in-flight calls to finish before freeing their context. Require evidence from the native contract before implementing `Send` or `Sync` for a thread-bound resource.
- Prevent unwinding across ABI boundaries that prohibit it. Return the status required by the callback contract and report recoverable failures to the owner.

## Image and video buffers

Validate dimensions, layout, pixel format, and accessible length for untrusted files and system results. For single-plane BGRA8 with positive stride, check the following before creating a slice.

1. Require nonzero width and height. Convert to `usize` and use `checked_mul` to calculate `row_bytes = width × 4`.
2. Require `stride >= row_bytes`. Compute `(height - 1) × stride + row_bytes` with checked arithmetic. Verify that the readable buffer covers this range.
3. Enforce allocation limits separately. Negative strides, multiple planes, and GPU mappings have separate contracts. Never retain a slice after unmapping its storage.

Test zero dimensions, overflow, short strides, a truncated last row, and padded rows. For every new unsafe operation, explain how the safe wrapper prevents callers from violating its preconditions.

See [`M-UNSAFE`](../references/microsoft/guidelines.md#M-UNSAFE), [`M-UNSOUND`](../references/microsoft/guidelines.md#M-UNSOUND), [`C-VALIDATE`](https://rust-lang.github.io/api-guidelines/dependability.html#c-validate), and the [standard library safety comment policy](https://std-dev-guide.rust-lang.org/policy/safety-comments.html).

[Development standards](README.md) · [References](../references/README.md)
