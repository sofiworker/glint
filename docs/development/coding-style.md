# Coding style

Use the [stable toolchain](../../rust-toolchain.toml) and Rust 2024. Run `cargo fmt --all --check` before review. If formatting is needed, run `cargo fmt --all` and inspect the diff.

## Names and control flow

- Use `snake_case` for modules, functions, and variables, `UpperCamelCase` for types and traits, and `SCREAMING_SNAKE_CASE` for constants. The package `glint-platform` is imported as `glint_platform` in Rust.
- Choose short names that convey intent in context. For example, `row_stride_bytes` distinguishes byte stride from pixel width. Document units, sources, or limits for non-obvious numeric values.
- Start private. Choose `pub(super)`, `pub(crate)`, or `pub` according to the callers that need access. Use early returns for preconditions and exhaustive matches on enums for mutually exclusive states.
- Write comments and Rustdoc in English. Explain invariants and design decisions. Remove comments that repeat the code, debugging macros, and temporary placeholder calls.

## Lint exceptions

The [workspace manifest](../../Cargo.toml) selects individual Clippy lints. Avoid enabling the entire `restriction` or `pedantic` group. Fix the cause of a warning first. For justified exceptions, apply `#[expect(lint_name, reason = "...")]` to the smallest affected item. Give a verifiable reason so reviewers can assess it. Rust can flag an unfulfilled expectation once the warning disappears.

Use `#[allow(..., reason = "...")]` only with a specific justification, such as a warning that depends on the compilation target. Never bypass CI with a global `allow(warnings)`. The `#[expect]` attribute controls lint diagnostics. See [error handling](error-handling.md) for `Result::expect`.

Related rules include [`C-CASE`](https://rust-lang.github.io/api-guidelines/naming.html#c-case), [`M-DOCUMENTED-MAGIC`](../references/microsoft/guidelines.md#M-DOCUMENTED-MAGIC), [`M-LINT-OVERRIDE-EXPECT`](../references/microsoft/guidelines.md#M-LINT-OVERRIDE-EXPECT), and [`M-STATIC-VERIFICATION`](../references/microsoft/guidelines.md#M-STATIC-VERIFICATION).

[Development standards](README.md) · [References](../references/README.md)
