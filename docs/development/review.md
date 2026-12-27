# Review checklist

Select the checks that apply. Provide evidence and explain any gaps. For documentation changes, verify commands, relative links, and agreement between the English requirements and their entry points. Check both languages for changes to localized pages.

## All Rust changes

- [ ] Each change belongs in the owning crate. Public interfaces expose only what callers need. New dependencies have been reviewed for functionality, licenses, targets, and features.
- [ ] Tests cover success, failure, and boundary conditions. Bug fixes include a regression test that catches the original issue.
- [ ] [Workspace checks](testing.md) pass. Local lint exceptions have verifiable reasons. The change excludes build artifacts and personal data.

## Additional checks by risk

- [ ] **Native interfaces** — Verify threading, handle ownership, callback removal, cleanup order, and the preconditions of each unsafe operation.
- [ ] **Background tasks** — Bound queues. Ensure cancellation and stop commands work under load and late messages cannot affect new sessions.
- [ ] **UI** — Check narrow windows, themes, languages, keyboard navigation, accessible names, and the ability to restore or exit after closing a window.
- [ ] **Media and privacy** — Inspect an actual export. Verify that redactions are flattened into the output and removable layers, thumbnails, and metadata cannot reveal the source. Check logs for user content.
- [ ] **Performance** — Compare Release measurements before and after the change under the same conditions. Include peaks, latencies, and measurement conditions.
- [ ] **Distribution** — Check user documentation, license notices, package contents, and checksums. Report signing and installation verification separately.

## Review summary template

```md
### Change and user impact
### Implementation and trade-offs
### Test environment and reproduction steps
### Results and evidence
### Untested scenarios and remaining risks
```

[Development standards](README.md) · [References](../references/README.md)
