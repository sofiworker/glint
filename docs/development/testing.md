# Testing and CI

Run the same checks as the [Windows workflow](../../.github/workflows/windows.yml) from the repository root.

```sh
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
cargo doc --workspace --no-deps --locked
```

`--all-targets` includes Cargo targets such as libraries, binaries, and examples for the current platform. Run documentation examples separately and build the documentation to check API links. Test supported feature combinations when optional features change. For native or performance changes, run `cargo build --workspace --release --locked` and exercise the affected paths.

## Automated checks

| Tool | Workspace policy |
| --- | --- |
| rustfmt | Use Rust Edition 2024 and style edition 2024. |
| rustc | Reject unused must-use results and implicit unsafe operations in unsafe functions. |
| Clippy | Check safety comments, safety contracts, error and panic documentation, unexplained lint allowances, production `unwrap`, debug macros, and unfinished implementation macros. |
| rustdoc | Reject broken intra-doc links. |

Members must inherit lints through `workspace = true` under `[lints]`. Clippy treats warnings as errors in CI through `-D warnings`. Reviewers must still verify that safety comments are accurate, queues are bounded, and exported redactions cannot be reversed.

## Test coverage

- Keep unit tests close to the implementation. Cover success, boundaries, and errors. For fixes, reproduce the failure with an assertion and then verify the fix.
- Test cross-module behavior through public interfaces in each member's `tests/` directory. Pure logic tests must run independently of the desktop, system locale, and execution order.
- Drive UI tests through accessible controls. Record the system, inputs, actions, outputs, and recovery steps for native tests. Use synthetic content for privacy tests.
- For packaging changes, check the executable, notices, installers, and checksums against the [release guide](../../release/README.md). Record package creation and actual installation tests separately.

Related rules include [`M-INTEGRATION-TESTS`](../references/microsoft/guidelines.md#M-INTEGRATION-TESTS), [`M-TAUTOLOGICAL-TESTS`](../references/microsoft/guidelines.md#M-TAUTOLOGICAL-TESTS), and [`C-EXAMPLE`](https://rust-lang.github.io/api-guidelines/documentation.html#c-example).

[Development standards](README.md) · [References](../references/README.md)
