# Unified plugin system

[Architecture](architecture.md) · [Media plugins](media-plugins.md) · [Development standards](README.md)

**Status — The common metadata model is now a placeholder crate.** [`glint-plugin-api`](../../crates/glint-plugin-api/) defines the host ABI version, family-specific capability names, execution model, permission declarations, manifest validation and an in-memory catalog. It does not discover files, load DLLs or SOs, execute third-party code, or promise binary compatibility. The application-level `PluginHost`, `MediaHost` and `StorageHost` runtime types are not implemented yet. Existing built-in media decoding remains on its current independent path.

## Goals

Glint has one plugin system at the application boundary. A plugin belongs to a capability family and uses the family contract that matches its data and lifetime.

| Family | Initial capabilities | Typical examples |
| --- | --- | --- |
| Media | Image and video decoders, image and video encoders, audio decoders and encoders, demuxers and muxers | RAW image development, an additional video codec, a media container provider |
| Storage | Remote browsing, reading, writing and synchronization | A network disk, object storage, a WebDAV account, a cloud drive |

The planned common host model covers identity, version negotiation, discovery policy, permissions, execution boundaries, cancellation, shutdown and diagnostics. A media plugin never receives storage credentials. A storage plugin never receives editable pixel buffers unless a future capability explicitly grants a bounded transfer.

## Boundaries

```text
glint-app
  └─ PluginHost (planned)        admission, user choice, sessions, cancellation and shutdown
       ├─ MediaHost (planned)    decode, encode, demux, mux and frame ownership
       └─ StorageHost (planned)  browse, read, write, sync and credential policy

glint-plugin-api       shared manifest, ABI version and capability declarations
glint-platform         native loading, process launch, OS handles and thread cleanup
glint-media            built-in codecs and safe media frame types
glint-core             geometry, time ranges and identifiers without OS handles
glint-ui               file and remote-item presentation without plugin calls
```

`glint-plugin-api` contains declarations that can be shared by a host and an SDK. The host remains in `glint-app`. Native loading and process management remain in `glint-platform`. Media frame validation stays in `glint-media`, and storage credentials stay in the host or an OS credential service.

## Common manifest

Every installed plugin has a manifest that can be read without executing the plugin. The first schema must contain at least the following fields.

| Field | Purpose |
| --- | --- |
| `id` | Stable lowercase provider ID. It is the catalog key and must never change after publication. |
| `name` and `version` | Human-readable display data. The release version is separate from the host ABI version. |
| `family` | `media` or `storage`. The family selects the independent contract and permission policy. |
| `capabilities` | A bounded list of family-specific decoder, encoder, storage or transport capabilities. |
| `host_abi` | Major and minor compatibility version. A major mismatch rejects registration. |
| `execution` | `in_process` or `out_of_process`. Storage plugins should default to a worker process because they handle network access and credentials. |
| `permissions` | Explicit requests such as local file access, network access or credential-store access. |
| `entrypoint` | A library path or worker identifier resolved inside a trusted plugin directory. |
| `targets` | Operating system and architecture declarations. A manifest is never enough to claim support for an untested target. |

The placeholder crate validates IDs, names, versions, capability ownership and duplicate registrations. It deliberately does not parse a disk format yet. `targets` belongs to the proposed disk schema and is not represented in the current in-memory model. The next implementation should select a versioned, bounded format such as JSON, define target identifiers and path rules, then map it into the safe Rust model.

## Media plugin contract

Media plugins are part of the plugin system even when they only decode one image or video format. Their capabilities cover the complete media boundary rather than only a file extension.

### Image and video

- Probe a bounded source prefix and return a classified match.
- Open a session bound to one source identity.
- Report dimensions, orientation, stream metadata, pixel layouts and color metadata.
- Plan a preview, region, full-image or timed-frame request before allocation.
- Fill host-owned, validated CPU planes or return a classified failure.
- Poll cancellation during long decode or encode operations.
- Close sessions once on their owning worker after success, failure or cancellation.

### Audio and containers

- Audio decoders expose sample format, channel layout, sample rate and timestamps.
- Video decoders expose frame timestamps, duration when known, color metadata and seek behavior.
- Demuxers and muxers keep packet ownership and stream timing explicit.
- Encoders and confirmed exports use acknowledged completion and independent shutdown from disposable previews.

V1 plugins exchange CPU-owned planes and packets. GPU texture leases remain outside the first ABI until device identity, synchronization and release are proven. The current built-in OxideAV and Media Foundation path stays independent of the plugin ABI until this contract is stable.

## Storage plugin contract

Storage plugins are a separate family under the same host. They do not become media decoders merely because they can return a file. The host opens a storage item first, then passes a bounded read interface to the selected media provider.

### Operations

| Operation | Contract |
| --- | --- |
| Browse | Return stable item IDs, display names, type hints, sizes and modification tokens. Do not return unbounded directory results. |
| Read | Read bounded ranges or a cancellable stream through a host-owned buffer. Preserve the remote item identity while a media session is active. |
| Write | Require an explicit user operation, report conflicts and acknowledge final publication. Never replace a remote item silently. |
| Sync | Use an explicit scope, conflict policy and cancellation path. Keep credentials and refresh tokens in the host or OS credential service. |

Storage plugins must not receive arbitrary local paths, raw credential values or unrestricted network access. A credential-store request asks the host to retrieve or use a credential on the plugin's behalf. The host decides which account and remote root are visible. A storage provider failure must preserve local edits and leave the source document usable.

## Loading and trust

The planned host flow is as follows.

1. Read manifests from designated installation directories without loading code.
2. Validate the target, ABI major, provider ID, capability family, permission set and entrypoint path.
3. Apply the user's enablement and trust policy. A manifest does not grant execution trust.
4. Load an in-process media plugin or launch an out-of-process storage worker through `glint-platform`.
5. Negotiate the family-specific capability table and create a session on a worker.
6. Stop admission, cancel sessions, wait for in-flight calls, close sessions, call shutdown and release the library or worker last.

An in-process plugin shares the application's crash boundary. The first media SDK therefore needs strict buffer validation, bounded calls and an explicit statement that an unresponsive plugin cannot be forcibly cancelled safely. Storage plugins should use the out-of-process model by default so network failures, credentials and provider crashes do not share the viewer's process.

## Selection rules

The host selects a provider by capability and source identity.

1. Use a user-selected provider when it supports the requested operation.
2. Prefer built-in providers for the formats they already support.
3. Consider enabled plugins with a matching family, capability and format hint.
4. Break ties by stable provider ID and preserve the provider in the document session.
5. Retry only classified unsupported capability or unrecognized format results. Do not retry corruption, cancellation, invalid dimensions or resource-limit failures through another provider.

Media and storage selection stay separate. A storage provider can supply the source bytes, but it cannot decide how Glint decodes or edits them. A media provider can consume a host-owned source interface, but it cannot browse an account or write a remote destination without a separate storage operation.

## Delivery stages

| Stage | State | Required evidence |
| --- | --- | --- |
| Shared metadata model | Placeholder implemented | Unit tests cover family validation, duplicate capabilities, permissions and duplicate IDs. |
| Manifest file and catalog discovery | Planned | Parse bounded manifests, reject unsafe paths, handle duplicate IDs and run with no plugins installed. |
| Media provider ABI | Planned | Compare C and Rust layouts, validate buffers, test cancellation, version mismatch, missing symbols and teardown. |
| Storage provider ABI | Planned | Test account selection, remote browsing limits, range reads, write conflicts, credential isolation and worker shutdown. |
| Host integration | Planned | Register built-ins and plugins without changing viewer state, preserve late-result rejection and expose classified failures. |
| First external provider | Planned | Start with a redistributable media sample or a storage test provider, then verify packaging, permissions and recovery on Windows. |

The current image and video viewer can continue using built-in providers. The placeholder does not block CPU-first rendering, video playback work or CPUI integration. It becomes a prerequisite before adding third-party codec DLLs, a RAW provider or a network-disk provider.

[Media architecture](media-plugins.md) · [Media surface](media-surface.md) · [Architecture](architecture.md) · [Testing](testing.md)
