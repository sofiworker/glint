# Git commands and hooks

[Offline index](README.md) · [Glint Git conventions](../../development/git-conventions.md)

## Inspect the checkout

| Read-only command | What to check |
| --- | --- |
| `git status --short --branch` | Branch, staged and unstaged changes, and untracked paths. The first status column describes the index, the second describes the working tree. |
| `git worktree list --porcelain` | Each checkout's location, current revision, and branch or detached state. |
| `git diff` | Tracked changes outside the index. Open untracked files separately. |
| `git diff --cached` | The index relative to HEAD. With no initial commit, this shows the entire staged snapshot. |
| `git diff --cached --check` | Staged whitespace errors and newly introduced conflict markers. |

For example, `AM AGENTS.md` means the added file has since changed on disk. `AD src/main.rs` means the staged file was deleted from disk. A regular commit still includes that staged file. Resolve the discrepancy only within the user's approved scope. The status `??` identifies untracked files.

## Worktrees and staging

After a base commit exists, use one of the following alternatives for a new task. Confirm that the local `main` is the intended base and that the destination branch and directory are available.

```sh
git switch -c fix/tray-focus main
```

For isolation, create a linked checkout instead. The linked checkout has its own index and working files. Branch refs and most configuration are shared.

```sh
git worktree add -b fix/tray-focus .worktrees/fix/tray-focus main
```

To use an existing task branch, reuse its checkout or omit `-b` and the starting revision when adding an available branch. Avoid overriding Git's worktree protections.

For authorized staging, `git add -- path/to/file` captures the file's current content. Use `git add -p -- path/to/file` to select individual changes in tracked files. Review the full index afterward. A later edit does not update an existing staged snapshot automatically.

## Hook setup and troubleshooting

Git reads hooks from the configured `core.hooksPath` or its default hooks directory. A relative path is resolved from the directory where the hook runs. Glint's client-side hooks run at the working tree root. Inspect scripts before enabling them, especially in a new clone.

```sh
git config --show-origin --get core.hooksPath
git rev-parse --git-path hooks
```

An unset path usually gives no output from the first command. Check the default directory for existing active hooks. Sample files ending in `.sample` are inactive. Follow [local setup](../../development/git-conventions.md#local-checks) if no setup needs to be preserved. On Unix, if the hooks lack execute permission, run `chmod +x .githooks/pre-commit .githooks/commit-msg .githooks/pre-push`. Git for Windows supplies the shell used by these scripts.

- `pre-commit` runs before the commit message is finalized. A nonzero exit stops the commit.
- `commit-msg` receives the message file. Glint validates the text without rewriting it.
- `pre-push` runs before refs are transferred. Its failure stops the push. A remote connection may already have occurred.
- Local configuration does not travel with a clone. A pull request check supplies a second validation path for branch names and messages.

Use `bash scripts/test-git-policy.sh` from Git Bash to exercise the validator offline. These tests do not create commits or contact a remote.

Official manuals — [status](https://git-scm.com/docs/git-status), [diff](https://git-scm.com/docs/git-diff), [worktree](https://git-scm.com/docs/git-worktree), [switch](https://git-scm.com/docs/git-switch), [add](https://git-scm.com/docs/git-add), [commit](https://git-scm.com/docs/git-commit), and [hooks](https://git-scm.com/docs/githooks).
