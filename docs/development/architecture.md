# Architecture and dependencies

## Where code belongs

| Responsibility | Owner | Boundary |
| --- | --- | --- |
| Startup, tray, single instance, commands, packaging | [glint-app](../../crates/glint-app/) | Coordinate the UI and platform lifetimes. Decide when to query the OS and how to handle failures. |
| Image geometry, timelines, undo history | [glint-core](../../crates/glint-core/) | Use domain types that can be tested independently of the desktop. |
| Panels, themes, interaction state, text | [glint-ui](../../crates/glint-ui/) | Use CPUI types. Keep Win32 calls and device access out of views. |
| Still image codecs, color and pixel buffers | [glint-media](../../crates/glint-media/) | Decode, edit, filter and encode independently of the desktop and native bindings. |
| Shared plugin contracts | [glint-plugin-api](../../crates/glint-plugin-api/) | Define typed capability declarations, manifest validation and the future host ABI without loading native code. |
| Capture, file publication, native resources | [glint-platform](../../crates/glint-platform/) | Expose safe APIs that encapsulate system errors and thread constraints. |

For a crop, the UI provides a rectangle in core pixel coordinates. The media layer checks its bounds and copies the selected samples without changing precision. The application schedules edits and export. The platform layer publishes the encoded file without replacing existing data.

The [unified plugin foundation](plugin-system.md) owns one catalog, lifecycle supervisor, resource governor and diagnostic model for every plugin type. Media and storage are typed capability contracts under that host. [`glint-plugin-api`](../../crates/glint-plugin-api/) currently contains only safe metadata declarations. Runtime management belongs in `glint-app`, while native library loading and worker-process management belong in `glint-platform` after the contracts are reviewed.

The [media surface proposal](media-surface.md#ownership) separates the viewer’s placement and controls from native presentation. The application coordinates a CPU default, optional integrated and discrete GPUs, and recovery without discarding edits.

## Workspace rules

1. Manage members, dependency versions, shared lints, and Release settings in the [root manifest](../../Cargo.toml). Inherit workspace metadata and set `workspace = true` under `[lints]` in each member. Enable shared dependencies only in members that use them. Keep Cargo features additive.
2. Check the standard library and existing dependencies first. Review new dependencies for source, maintenance, license, target support, default features, and transitive dependencies. Use target tables for platform bindings, `build-dependencies` for build tools, and `dev-dependencies` for test tools.
3. Keep [Cargo.lock](../../Cargo.lock) in version control. After dependency changes, run `cargo tree --locked -d` to inspect duplicate versions and `cargo tree --locked -e features -p glint-app` to inspect enabled features. Review the [license configuration](../../release/licenses/about.toml) when adding a distributed dependency.
4. Prefer modules. Split a crate when there is a concrete need for reuse, independent testing, or dependency isolation. Identify the dependency the split removes or the boundary it makes independently testable.

Related rules include [`M-CARGO-WORKSPACE`](../references/microsoft/guidelines.md#M-CARGO-WORKSPACE), [`M-CRATES-FLAT-FOLDER`](../references/microsoft/guidelines.md#M-CRATES-FLAT-FOLDER), [`M-FEATURES-ADDITIVE`](../references/microsoft/guidelines.md#M-FEATURES-ADDITIVE), and [`M-DONT-LEAK-TYPES`](../references/microsoft/guidelines.md#M-DONT-LEAK-TYPES).

[Development standards](README.md) · [References](../references/README.md)
