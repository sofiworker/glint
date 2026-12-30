# Unified plugin foundation

[Architecture](architecture.md) · [Media provider research](media-plugins.md) · [Development standards](README.md)

**Status — The metadata placeholder is implemented.** [`glint-plugin-api`](../../crates/glint-plugin-api/) defines plugin identity, capability types, execution preference, permission requests, manifest validation and one in-memory catalog. The application host, runtime lifecycle, resource governor, metrics, manifest discovery, code loading and stable binary ABI are not implemented. Built-in image and video providers still run through their existing application paths.

## System model

Glint has one plugin foundation. It owns the cross-cutting rules that every plugin follows. Media, storage and future capabilities are typed extension contracts managed by that foundation.

| Capability type | Examples | Domain-specific contract |
| --- | --- | --- |
| Media | Still-image and video decode, audio decode, image and video encode, demux and mux | Probe inputs, report metadata, plan bounded outputs, exchange validated frames or packets, support cancellation and close sessions |
| Storage | Remote browse, ranged reads, writes and synchronization | Expose stable remote item identities, bound results, mediate credentials, report conflicts and acknowledge publication |

These types may have different APIs, data models and execution needs. They share one plugin identity model, catalog, trust policy, lifecycle supervisor, resource accounting and diagnostics. A plugin declares the capability types it implements. The host applies permissions and budgets to each admitted instance. No capability type owns a separate plugin system.

## Architecture boundary

```text
glint-app
  └─ PluginHost (planned)
       ├─ admission, trust and enablement
       ├─ lifecycle and session supervision
       ├─ resource budgets, backpressure and metrics
       └─ PluginInstance (one per admitted provider)
            └─ typed capability contracts
                 ├─ Media: image, video, audio and containers
                 ├─ Storage: remote browse, read, write and sync
                 └─ Future capability types

glint-plugin-api   shared identity, manifest and capability declarations
glint-platform     dynamic-library and worker-process wrappers, OS limits
glint-media        built-in media codecs, frame validation and pixel operations
glint-core         geometry, time ranges and identifiers without OS handles
glint-ui           user interaction and presentation without plugin calls
```

The host belongs in `glint-app`. `glint-plugin-api` owns contracts and portable metadata. Native library loading, process launch and operating-system resource queries belong behind safe `glint-platform` APIs. Capability implementations stay in their owning provider. Views receive prepared results and do not own plugin sessions.

Built-in providers and installed providers should register through the same capability adapter once the host contract exists. This lets the application apply the same source selection, cancellation, resource budgets and observability to bundled codecs and future extensions. Current built-in decode paths have not been moved behind that host yet.

## Shared host responsibilities

### Lifecycle

The host owns provider admission and the state transitions for every plugin type:

```text
discovered → validated → enabled → starting → running → draining → stopped
                                      ↘ failed
```

The host validates metadata before execution, checks trust and permissions, creates sessions, rejects new work during shutdown, cancels disposable requests, drains confirmed operations, closes sessions on their owning execution boundary and releases the library or worker last. Reopen and retry operations use new session identifiers so late results cannot mutate a newer document. Restart policy is explicit and bounded.

### Memory and leak handling

The host accounts for host-owned frame and packet buffers, queued bytes, concurrent sessions and outstanding leases. It defines per-instance and per-session byte budgets, allocation limits and overload behavior. Capability adapters validate dimensions and lengths before accepting memory. Buffers have explicit owners and release points.

In-process code shares the application's address space. The host cannot generally identify every allocation made by an arbitrary plugin, forcibly reclaim leaked memory or safely stop a stuck call. In-process execution therefore requires a trusted provider and cooperative resource contracts. Out-of-process execution provides a reclaimable process boundary. Hard memory or CPU enforcement still needs platform-specific limits and monitoring. Killing a worker reclaims its process memory but can interrupt an unacknowledged operation, so confirmed writes and exports need a separate completion protocol.

### Performance and health

The host applies bounded queues, backpressure, concurrency limits, operation deadlines and cancellation. It records provider-scoped counters and timings such as request latency, queue depth, bytes in flight, working-set observations, completed operations and failures. Media adapters can add decode throughput and frame-drop measurements. Storage adapters can add remote latency, transfer bytes and retry counts. User file content, pixels, credentials and full paths stay out of diagnostics.

Measurements guide policy. A slow or failing provider can be marked unhealthy, have new work withheld or be disabled after an explicit policy decision. The host does not silently retry corruption, cancellation or resource-limit failures through another provider.

## Manifest and capability declarations

An installed plugin has metadata that can be inspected without executing its code.

| Field | Purpose |
| --- | --- |
| `id` | Stable lowercase provider identifier and catalog key |
| `name` and `version` | Display identity and provider release version |
| `host_abi` | Major and minor host-contract compatibility version |
| `capabilities` | One or more typed contracts such as `media.video-decoder` or `storage.reader` |
| `execution` | Requested execution boundary, subject to host trust and isolation policy |
| `permissions` | Requests for mediated local-file, network or credential-store operations |
| `entrypoint` | Library path or worker identifier resolved inside an approved plugin directory |
| `targets` | Operating system and architecture declarations for the package |

The current Rust placeholder validates IDs, names, versions, nonempty capability lists, duplicate capabilities, entrypoint values and duplicate catalog IDs. A single catalog indexes providers by capability domain. The proposed on-disk fields `targets` and capability API versions are not yet represented or parsed. A future schema must be bounded, versioned and path-safe. A manifest request is not permission to execute code or access a resource.

## Capability contracts

### Media

Image and video decoding, encoding, audio, demuxing and muxing are typed media capabilities under the shared host. Provider contracts should probe a bounded source prefix, report format and stream metadata, plan output dimensions before allocation, fill host-owned CPU planes or packets, poll cancellation and close sessions reliably. Video adds timestamps, seeking and duration when known. Audio adds sample rate, channel layout and presentation timing.

V1 external media contracts should exchange validated CPU-owned planes and packets. GPU texture leases require device identity, synchronization and release rules before they can cross a plugin boundary. The current OxideAV and Media Foundation implementations remain built-in providers until a host adapter and its lifecycle tests are implemented.

### Storage

Network drives, object stores, WebDAV and cloud providers implement storage capabilities under the same host. A storage provider returns stable remote item identifiers and bounded browse results. Reads use host-owned bounded buffers or cancellable streams. Writes require an explicit user operation and report conflicts and final publication. Synchronization declares its scope and conflict policy.

The host mediates account selection and credential-store use. Plugins do not receive raw tokens or unrestricted local paths. When a user opens a remote item, a storage capability supplies a bounded source to a media capability. The media capability decodes that source. Remote writes remain explicit storage operations. These typed data paths share host admission and lifecycle supervision.

## Execution and trust

Every provider uses the same admission checks. The host verifies identity, ABI, target, requested capabilities, permissions, resolved entrypoint and user trust before loading code or starting a worker. Dependency lookup is restricted to approved locations. Updates take effect only after active sessions drain and the provider is restarted.

The host chooses an execution boundary per provider and policy. Trusted built-in code can use an in-process adapter when latency or data movement requires it. Third-party code that handles credentials, network operations or untrusted media should prefer a worker process when the capability supports that model. The manifest cannot grant itself trust. A worker that stops responding is bounded by a shutdown deadline, then the host reports failure and applies the approved termination policy.

## Selection and data flow

1. Identify the required typed capability from the operation and source.
2. Apply the user's enabled-provider choice and the host's trust and permission policy.
3. Prefer a built-in or installed provider that advertises the requested capability and format.
4. Bind the selected provider, source identity and session generation to the operation.
5. Retry only classified unsupported-capability or unrecognized-format results.

Opening a cloud image uses a storage reader to provide source bytes, then an image decoder capability to produce a validated frame. Opening a local video uses a video decoder capability. Both operations pass through the same host lifecycle, resource budget and diagnostics. The provider types do not become separate catalogs or supervisors.

## Delivery stages

| Stage | State | Evidence required |
| --- | --- | --- |
| Shared metadata model and catalog | Implemented placeholder | Unit tests cover plugin IDs, duplicate declarations, typed capability indexing, permission metadata and duplicate plugin IDs |
| Host lifecycle contract | Planned | Fake providers verify admission, start, session ownership, cancellation, drain, failure and shutdown order |
| Resource governor and observability | Planned | Boundary tests cover bytes, queues, concurrency, deadlines, retained leases, operation latency and overload behavior |
| Execution adapters | Planned | Compare trusted in-process adapters with worker isolation, crash recovery, process cleanup and Windows resource limits |
| Built-in media integration | Planned | Register current image and video providers through typed capabilities without changing viewer semantics |
| External media capability | Planned | Test ABI compatibility, malformed frames, cancellation, missing symbols, timeouts and teardown |
| Storage capability | Planned | Test account mediation, bounded browse and reads, write conflicts, credential privacy, worker recovery and synchronization scope |

The next implementation increment should define the host lifecycle and resource-accounting contracts with fake providers. It should exercise normal shutdown, cancellation, pressure and failed providers before dynamic loading. The current image and video viewer can continue using built-in providers during this work.

[Media provider research](media-plugins.md) · [Media surface](media-surface.md) · [Architecture](architecture.md) · [Testing](testing.md)
