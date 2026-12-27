# Conventional Branch

[Offline index](README.md) · [Glint task branches](../../development/git-conventions.md#task-branches)

## Upstream model

The trunk has a stable name such as `main`. A task branch combines a type, a slash, and a brief description. The prefix tells reviewers the purpose of the branch. A team may document additional types.

| Upstream purpose | Prefix examples | Glint choice |
| --- | --- | --- |
| Add functionality | `feature/`, `feat/` | `feat/image-zoom` |
| Correct behavior | `bugfix/`, `fix/` | `fix/tray-focus` |
| Urgent correction | `hotfix/` | Use `fix/` and describe urgency in review. |
| Prepare a release | `release/` | Use a short-lived `chore/` or `build/` branch for preparation. |
| Maintenance | `chore/` | `chore/update-dependencies` |

Upstream allows lowercase letters, digits, hyphens, and dots in the description. Separators cannot be adjacent or appear at either end. A ticket number may be included when useful. Upstream also documents agent-specific prefixes. Glint uses task intent for all contributors.

## Project differences

Glint omits dots, long aliases, and agent-specific prefixes. It adds `refactor`, `docs`, `test`, `perf`, `build`, and `ci`. Keep one slash between the type and topic. A branch name describes the work as a whole. A commit subject describes a single change within that branch.

| Avoid | Use |
| --- | --- |
| `feature/Video_Trim` | `feat/video-trim` |
| `fix/tray--menu` | `fix/tray-menu` |
| `docs/setup/windows` | `docs/windows-setup` |
| `chore/bump-1.2` | `chore/bump-version` |

Upstream source — [Conventional Branch](https://conventionalbranch.org/).
