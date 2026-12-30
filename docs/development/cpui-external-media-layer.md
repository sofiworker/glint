# CPUI external media layer proposal

**Status** Local draft for discussion. No upstream issue or pull request has been opened.

This proposal requests a renderer-neutral way to display externally rendered media inside a CPUI layout while keeping CPUI controls, input and accessibility in the host window. It does not request image decoding or new Gray8 and RGB8 drawing APIs.

## Draft upstream issue

### Title

Support external media layers composed with CPUI controls

### Problem

Applications that render images or timed media outside the CPUI renderer need to place that output within a CPUI view. CPUI 0.4.3 exposes a borrowed native window handle and display connection through `Ui`, which lets an application find the parent window. It does not define how an external surface should follow a layout region, appear beneath overlapping CPUI controls, or share input and lifecycle behavior with the host.

A Windows probe using CPUI 0.4.3 and SDL 3.4.22 attached SDL software drawing to a child `HWND`. Synthetic Gray8 and RGB8 PNGs displayed in the child. A fresh on-screen rerun confirmed that Tab followed by Enter activated the parent CPUI button. A coordinate mouse click at the overlapped toolbar position did not reach the control. The captured image showed the opaque child above and hiding the translucent toolbar. The child followed CPUI resize and full-screen changes and released the SDL canvas before destroying the child. An earlier pointer-click observation was not reproducible in the fresh run. This is a Windows feasibility result, not evidence of cross-platform support.

A separate Windows probe placed a transparent, always-on-top CPUI window over the SDL child. After the SDL child was activated, the RGB gradient remained visible through the transparent parts and behind the semi-transparent CPUI panel. Its button accepted a pointer click and `Enter`. The first version covered the whole parent window, so it also intercepted the parent toolbar. It also kept its original screen rectangle when the SDL child entered full screen. This demonstrated desktop alpha composition while exposing the need for explicit clipping, geometry, z-order and focus coordination.

A follow-up kept both windows in one CPUI process, limited the overlay to the media rectangle, recalculated that rectangle in screen coordinates and requested a short repaint interval while the overlay was open. A fresh rerun showed the RGB gradient under the transparent overlay and accepted a coordinate pointer click and `Enter`. It followed a resize from 860 × 620 to 1120 × 760, full-screen entry and exit, and child teardown. Earlier study evidence reports minimize and restore alignment, which was not repeated in the fresh rerun. This is an application-owned synchronization workaround. It does not provide same-window composition or prove that CPUI has an external-layer contract. Treat both probes as diagnostic experiments, not as a replacement for that contract.

A later standalone SDL 3.4.22 probe passed a prepared still texture, four successive RGBA8 frames and three NV12 frames through the same SDL software and D3D11 renderers. This supports the shared presenter boundary for still images and prepared video frames. It does not solve same-window composition. The proposal remains focused on presenting external media below CPUI controls while retaining the host's input, accessibility and lifecycle.

The current reference path remains `custom_area` and `App::paint`, where CPUI controls and media share one composition. The proposed capability would let an application use an external presenter without losing that integration.

### Requested capability

Please provide a documented integration point that associates an external media layer with a CPUI layout region. The exact API and composition mechanism can follow CPUI's renderer architecture. The contract should cover the following behavior.

- After layout, the host can provide the final clipped region, physical pixel extent, scale, visibility and a revision or equivalent way to identify stale layout updates.
- External media appears below overlapping CPUI controls. A translucent control must blend with the media beneath it rather than reveal the parent background or be hidden by an opaque child.
- CPUI keeps its event loop, hit testing, focus order, keyboard activation and accessibility tree. Pointer capture and cancellation continue to work when controls overlap the external region.
- Resize, scale changes, full-screen transitions, minimize and restore, zero-sized regions, host close and presenter failure have defined notifications and cleanup order. Native resources are released before their owning host window is destroyed.
- Unsupported platforms and initialization or presentation failures can retain the existing CPUI paint path.

The surface should remain renderer-neutral. An implementation may use host composition, a transparent CPUI overlay, or another mechanism that satisfies the visible composition and input contract. The application should not need a second event loop.

### Minimal reproducer

Please include a sample that draws an animated synthetic pattern through an external presenter and places a fading translucent CPUI button over it. The button should increment a visible counter from pointer input and from keyboard activation. The sample should make it clear in a screenshot that the pattern remains visible through the button background.

### Acceptance criteria

- [ ] A screenshot shows an external pattern behind a translucent CPUI control, with expected blending and no opaque child covering the control.
- [ ] Pointer input activates the control inside the external region. Tab, Enter and Space preserve CPUI focus and activation behavior.
- [ ] Accessibility continues to expose the control through the host window.
- [ ] The external region follows CPUI layout through resize, full-screen entry and exit, minimize and restore, and supported scale changes.
- [ ] Empty or hidden regions suspend presentation without constructing invalid dimensions or retaining stale content.
- [ ] Closing the host retires the presenter and its callbacks before native host resources are destroyed.
- [ ] An unavailable presenter or injected failure returns to the regular CPUI paint path without losing application state.
- [ ] Unsupported targets report an explicit unsupported result and keep the regular CPUI paint path available.

### Out of scope

- Image or video decoding and media-provider selection.
- Adding Gray8, RGB8 or other source pixel formats to CPUI's drawing API.
- Choosing CPU, integrated GPU or discrete GPU devices on behalf of an application.
- Requiring SDL or another renderer dependency in CPUI.

Applications should continue to own decoding, prepared pixels, color interpretation, backend selection and recovery. A renderer may convert a validated source layout internally. This keeps CPUI focused on layout, composition, input and host-window lifecycle.

### Questions for maintainers

1. Is an external media layer that composes with CPUI controls a capability CPUI wants to support?
2. Which renderer or window lifecycle boundary should own the layout updates and presenter notifications?
3. Should the first integration use a host-provided compositing target, a transparent CPUI overlay, or another existing CPUI mechanism?
4. Which targets can provide the contract, and how should unsupported targets expose the fallback?

## Glint decision gate

The default Windows SDL software path renders still images into an offscreen target and copies the resulting region to CPUI for final composition. Video frames use the same SDL target and are borrowed synchronously during the CPUI paint callback. This preserves a single host window and its existing controls. A native CPUI external-layer API is still useful for eliminating the still-image cache copy and for future GPU textures. Keep automatic GPU promotion disabled.

The transparent-window probes do not clear this gate. The first version showed that an unsynchronized overlay becomes stale and can intercept unrelated controls. The follow-up shows that application-owned screen-coordinate polling can keep a media-sized overlay aligned through resize and full-screen changes, but it still requires z-order, focus, minimize and close coordination across two windows. The composition boundary remains outside CPUI.

The next increment is the native CPUI external-layer proposal. It should eliminate the remaining still-image copy, expose a supported layer lifetime and preserve the current CPU recovery path. Audio, seeking, GPU promotion and device-loss recovery stay separate. Keep the existing still-image decoder, source formats and export paths unchanged. Measure decode, conversion, upload, composition, memory and interaction latency separately.

See the [media surface design](media-surface.md#external-layer-integration) for Glint's ownership, fallback and layer-order requirements, and the [prototype evidence](media-surface.md#prototype-evidence) for the manual Windows observations.
