# API design

## Express constraints in types

- Distinguish logical screen coordinates, physical desktop coordinates, source image pixels, and media time at API boundaries. Keep Windows handles, CPUI objects, and raw pointers out of domain models.
- Validate invariants during construction. [PixelSize](../../crates/glint-core/src/image.rs) uses `NonZeroU32` for each dimension. [ClipRange](../../crates/glint-core/src/video.rs) uses private fields to enforce `start < end` and excludes the end time.
- Use `Option` when absence is the only alternative. Return `Result` when callers need to distinguish causes. Use a named enum for more than two modes or when a Boolean argument would be ambiguous.
- Borrow read-only inputs as `&str`, `&Path`, or `&[T]`. Document ownership transfer and copy costs when retaining inputs. For reusable output buffers, specify the valid range on success and the buffer state after failure.

## Public API review

| Area | Requirement |
| --- | --- |
| Accessors and conversions | Prefer direct names such as `start()`. Use `as_*` for cheap borrowed views, `to_*` for new values, and `into_*` for consuming conversions. Consider `TryFrom` for fallible conversions. |
| Return values | Consider `#[must_use]` when ignoring a return value risks misuse. Propagate errors with `?` and add context where needed. |
| Documentation | Start with the behavior. Describe units, bounds, thread requirements, ownership, and side effects. Include `# Errors`, `# Panics`, and `# Safety` where relevant. |
| Examples | Show typical inputs and failure boundaries for key APIs. Verify examples with `cargo test --workspace --doc --locked`. |

Related rules include [`C-CONV`](https://rust-lang.github.io/api-guidelines/naming.html#c-conv), [`C-GETTER`](https://rust-lang.github.io/api-guidelines/naming.html#c-getter), [`C-NEWTYPE`](https://rust-lang.github.io/api-guidelines/type-safety.html#c-newtype), [`C-CUSTOM-TYPE`](https://rust-lang.github.io/api-guidelines/type-safety.html#c-custom-type), [`C-VALIDATE`](https://rust-lang.github.io/api-guidelines/dependability.html#c-validate), [`C-FAILURE`](https://rust-lang.github.io/api-guidelines/documentation.html#c-failure), and [`C-EXAMPLE`](https://rust-lang.github.io/api-guidelines/documentation.html#c-example).

[Development standards](README.md) · [References](../references/README.md)
