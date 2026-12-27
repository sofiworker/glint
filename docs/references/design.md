# Desktop design references for Glint

[Documentation](../README.md) · [UI requirements](../development/ui.md) · [CPUI integration](../cpui.md)

This research note proposes design choices for review. The [project UI requirements](../development/ui.md) remain the source of adopted rules. The tray and preferences exist today. The capture, viewing, editing, and export examples describe future workflows.

## Which source answers which question?

| Question | Primary reference | How to use it in Glint |
| --- | --- | --- |
| How should the desktop app feel? | [Windows 11 design principles](https://learn.microsoft.com/en-us/windows/apps/design/design-principles) and [Windows command bars](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/command-bar) | Follow familiar Windows actions, keyboard behavior, and command priority. Implement the behavior with CPUI. |
| How should controls fit together? | [Fluent 2 layout](https://fluent2.microsoft.design/layout/) and [CPUI layout](https://cpui.io/guides/layout/) | Use proximity to group related actions. Adapt to the available container width in logical pixels. |
| What should draw attention in an editor? | [Adobe Spectrum 2 attention hierarchy](https://spectrum.adobe.com/foundations/attention-hierarchy) | Give the media and the current task priority. Use one prominent action group at a time. |
| What can the framework supply? | [CPUI design](https://cpui.io/guides/design/), [theming](https://cpui.io/guides/theming/), and [components](https://cpui.io/components/) | Check the locked version before introducing a new component or styling abstraction. |
| How can people operate the editor? | [WCAG2ICT for non-web software](https://www.w3.org/TR/wcag2ict-22/) and [CPUI accessibility](https://cpui.io/guides/accessibility/) | Use the W3C guidance to design checks for desktop software. Verify the actual Windows accessibility tree and interactions. |

## Visual decisions to prototype

### Keep the artwork distinct from control states

The [Twilight mark](../../.github/assets/brand/README.md) already combines coral, indigo, and warm white. Try neutral surfaces and a single action accent per appearance. Reserve recording and error colors for their respective states, paired with text and distinct icons. Keep the canvas surround neutral so it does not tint the perceived colors of the image.

The [preferences panel](../../crates/glint-ui/src/panel.rs) calls `Theme::with_accent` separately for light and dark appearances. The following ratios use opaque sRGB colors and the [W3C contrast formula](https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio), rounded to two decimals.

| Background | Text | Ratio | Implication |
| --- | --- | ---: | --- |
| Current light accent `#1263AD` | White | 6.15:1 | Keep as a working baseline. |
| Current dark accent `#65DCCE` | Black | 12.68:1 | Keep as a working baseline. |
| Brand coral `#FF754B` | White | 2.66:1 | Avoid this pair for text. |
| Brand coral `#FF754B` | Black | 7.90:1 | A viable text pair if testing a coral action. Check the button edge against the surrounding surface separately. |

These calculations cover the solid color pairs only. Inspect hover, pressed, selected, disabled, and keyboard focus states in context. Check [Windows contrast themes](https://learn.microsoft.com/en-us/windows/apps/design/accessibility/high-contrast-themes) separately from [light and dark appearances](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/color).

### Layout, text, and motion

- **Spacing.** Try a 4-unit base in CPUI logical pixels. Start with 4 for an icon and its label, 8 between related controls, 16 between groups, and 24 around preferences. These are starting points derived from Fluent spacing. Preserve usable hit areas when the glyph is small.
- **Type.** Start with CPUI 0.4.3's Windows defaults of 14 for body text, 12 for notes, 18 for headings, and 24 for titles at scale 1. Use the [Windows type hierarchy](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography) to choose emphasis. Test Chinese glyphs, English labels, and elapsed time at enlarged system text sizes.
- **Density.** Scope `Theme::compact()` to dense toolbars with `Ui::with_theme`. Keep the active tool, confirmation, and cancel actions reachable when labels wrap. Move infrequent commands into an overflow menu first.
- **Motion.** Follow [Windows motion guidance](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/motion). CPUI defaults to a 120 ms base transition. Use `Theme::motion_effects` for individual categories and `motion = 0.0` to disable built-in transitions. Keep the pointer, selection rectangle, and playhead aligned with input. Verify the Windows animation preference independently. The ability to disable motion in a theme alone does not establish automatic OS integration.

## Decisions by workflow

| Surface | Proposed interaction | Failure or edge case to test |
| --- | --- | --- |
| Resident tray | Keep the [CPUI Desktop](https://cpui.io/guides/desktop/) single instance. Distinguish opening preferences, returning to the tray, and quitting. | Hide the [notification icon](https://learn.microsoft.com/en-us/windows/win32/shell/notification-area) in overflow or simulate tray creation failure. The user can still restore or quit. |
| Capture | Follow the [Windows Snipping Tool](https://support.microsoft.com/en-us/windows/apps/use-snipping-tool-to-capture-screenshots) distinction between still and video capture. Show the chosen mode and region before capture. | Cancel without writing a file. Move a selection across monitors with different scales and check the captured pixel bounds. |
| Redaction | Separate opaque redaction from cosmetic blur. Make the editable preview reversible. Apply the mask to exported pixels and clipboard output. | Reopen the output independently. Check transparency, thumbnails, metadata, editable layers, and clipboard formats for original content. See the [privacy review](../development/review.md). |
| Image viewer | Start with the image, zoom, fit, and edit actions. Reveal tools on entry to editing. Use [CPUI canvas](https://cpui.io/components/canvas/) for selection geometry and built-in controls for commands. | Switch between fit and 100% on a scaled display. Check that a source-pixel selection still covers the same content. |
| Recording | Keep an explicit recording indicator, elapsed time, and Stop reachable while the preferences window is closed. Distinguish stopping, saving, and saved. | Hide the tray icon and attempt to stop. Simulate a full disk during finalization. Show a recoverable error and avoid a false success notification. |
| Video trim | Use a [slider](https://cpui.io/components/slider/) for playback position and a [range slider](https://cpui.io/components/range-slider/) for in/out points. Provide labeled time fields and actions to set either endpoint from the playhead. | CPUI permits coincident thumbs. [ClipRange](../../crates/glint-core/src/video.rs) requires `start < end`. Show the invalid range and disable export until it is nonempty. Test both endpoints independently. |

The [CPUI design guide](https://cpui.io/guides/design/) describes GPU child layers as planned. Validate native video composition, clipping, overlay order, and input routing on Windows before depending on an embedded playback surface. Keep playback controls usable independently of that experiment.

## Accessibility checks for a prototype

WCAG2ICT provides guidance for non-web software. These checks cover selected criteria and do not establish conformance.

- [Text contrast](https://www.w3.org/TR/wcag2ict-22/#contrast-minimum) and [non-text contrast](https://www.w3.org/TR/wcag2ict-22/#non-text-contrast) — Check ordinary text at 4.5:1 and essential visual cues for controls and states at 3:1 against adjacent colors, subject to the criteria's exceptions. Inspect selection outlines on light, dark, and busy images.
- [Focus visibility](https://www.w3.org/TR/wcag2ict-22/#focus-visible) and [obscured focus](https://www.w3.org/TR/wcag2ict-22/#focus-not-obscured-minimum) — Navigate without a mouse. Open and dismiss an overflow menu, verify focus returns, and check that a fixed footer does not hide focused controls.
- [Dragging movements](https://www.w3.org/TR/wcag2ict-22/#dragging-movements) — Offer a single-pointer alternative wherever dragging is nonessential. For example, select two corners with separate clicks or set trim endpoints with buttons. Test keyboard operation separately.
- [Multiple slider thumbs](https://www.w3.org/WAI/ARIA/apg/patterns/slider-multithumb/) — Use the interaction pattern as a reference. Check stable focus order and distinct names and values in Narrator. Use CPUI and AccessKit for native semantics.
- [Target size](https://www.w3.org/TR/wcag2ict-22/#target-size-minimum) — Review the 24 × 24 CSS pixel benchmark and its spacing and other exceptions. Measure actual pointer targets under Windows scaling. A glyph's width alone does not establish target size.

Start with the existing 480 × 366 and 320 × 280 preferences layouts in both languages. Repeat with increased text size, 100%, 150%, and 200% display scaling, contrast themes, and animations disabled. Use [CPUI tests](https://cpui.io/guides/testing/) for roles and state changes. Record native desktop and screen reader results separately.
