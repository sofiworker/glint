# Conventional Commits 1.0.0

[Offline index](README.md) · [Glint commit messages](../../development/git-conventions.md#commit-messages)

## Message structure

The first line starts with a type. An optional scope names the affected component in parentheses. A breaking change may add `!` immediately before the colon. Follow the colon with a space and a short description. A blank line separates the subject from the optional body. The body may have several paragraphs.

```text
fix(tray): Restore focus when opening preferences

The existing window could remain behind another application.

Refs: #123
```

A footer starts after a blank line. Use a token followed by `: ` and a value, or a token followed by ` #` and a reference number. Replace spaces in ordinary tokens with hyphens, as in `Reviewed-by`. A footer can span lines until the next footer starts.

## Types and breaking changes

- `feat` describes new functionality and commonly signals a minor release. `fix` describes a correction and commonly signals a patch release.
- Other types are allowed upstream. They carry no automatic version meaning unless the change is breaking. Glint defines its accepted types in the project policy.
- A breaking change can belong to any type and commonly signals a major release. Put `!` in the header and describe the impact there, or add a `BREAKING CHANGE:` footer. Both may appear together. The upstream `BREAKING-CHANGE` token is equivalent. Glint prefers the spaced form.
- Upstream treats the structural tokens case-insensitively except for the uppercase breaking-change token. It leaves the language and numeric subject limit to projects. Glint uses lowercase types, English prose, and a 72-character header limit.

```text
refactor(core)!: Require explicit pixel dimensions

BREAKING CHANGE: Pass width and height when constructing a frame.
```

Keep independent changes separate when they need different explanations or could be reverted independently. Review the staged diff before writing the description.

Upstream source — [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/).
