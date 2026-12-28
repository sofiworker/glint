# CPUI views and interaction

See the [integration guide](../cpui.md) for the current implementation and examples. Use these requirements when designing and reviewing interactions.

## Lifecycle

- Use CPUI Desktop for single-instance activation, tray integration, and event wakeups. Start without a window by default. A second launch opens preferences. Keep a visible exit action when the tray is unavailable.
- Release rendering resources when a window closes. The application owns session state that must survive reopening. Resolve unsaved changes and active tasks before quitting.
- CPUI may call `ui` several times per frame. Trigger system queries, disk writes, shortcut registration, and task creation from explicit events so layout passes cannot repeat side effects.

## Components and behavior

Check [CPUI components](https://cpui.io/components/) and examples for the locked version first. Prefer built-in layouts, inputs, menus, focus management, animations, and themes. Use `cpui-icons` for actions. Reserve custom drawing for needs such as an editing canvas that existing components cannot express. Provide keyboard controls and accessibility semantics for custom elements.

- Use semantic theme colors. Verify legibility in light, dark, and system modes. Convey status in text. Respect reduced motion preferences and keep operation success independent of animation completion.
- Use stable message IDs in the English and Simplified Chinese [Fluent resources](../../crates/glint-ui/locales/). Follow the system language initially and fall back to English. Update titles, tooltips, accessible names, and tray menus together.
- Adapt layouts to available container width. Allow the body to scroll while keeping exit and restore actions reachable. Give icon buttons accessible names and make keyboard focus predictable.

## Viewer commands

Keep file actions in the viewer title bar. Group editing, zoom and display controls in the bottom toolbar. Match its background and navigation buttons to the window theme. Keep the toolbar visible while hovered and crop controls visible throughout selection. Group secondary commands in a popover and retain localized names and tooltips for icon buttons. Keep keyboard bindings in the guide. Place previous and next controls at the vertical midpoint of opposite canvas edges at all window sizes. Keep them available for repeated clicks while hovered, independently of the toolbar's idle fade. See [Windows command bars](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/command-bar) and [Apple toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars).

## Acceptance

Drive controls by role and accessible name with `cpui-test`. Cover normal and minimum window widths, both languages, and theme switching. Verify affected tray, focus, screen reader, scaling, and multi-monitor behavior on Windows. Offscreen tests cover only part of desktop integration.

See [Getting started](https://cpui.io/guides/guide/), [Layout](https://cpui.io/guides/layout/), [Accessibility](https://cpui.io/guides/accessibility/), and [Testing](https://cpui.io/guides/testing/).

[Development standards](README.md) · [References](../references/README.md)
