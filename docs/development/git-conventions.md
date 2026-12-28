# Git conventions

[Development standards](README.md) · [Offline Git references](../references/git/README.md) · [Agent instructions](../../AGENTS.md)

Glint uses [Conventional Branch](../references/git/branches.md) for task branches, [Conventional Commits](../references/git/commits.md) for messages, and [trunk-based development](../references/git/trunk.md) for integration. These links work offline. The project choices below take precedence over upstream examples.

## Before editing

Run these read-only checks in the intended repository. See [Git commands and hooks](../references/git/operations.md) for what each result means.

```sh
git status --short --branch
git worktree list --porcelain
git diff --stat
git diff --cached --stat
git config --show-origin --get core.hooksPath
```

- Identify existing staged, unstaged, and untracked changes. Preserve them. Avoid broad staging, cleanup, resets, automatic stashing, and switching branches with unrelated edits.
- **Before the first commit**, keep the current checkout intact. An unborn `main` has no base commit for a task worktree. Leave initialization changes for review unless the user explicitly requests the initial commit.
- **After initialization**, create or reuse a short-lived task branch before editing. Keep one verifiable increment per branch and integrate frequently. For isolation, use a worktree matching the branch, such as `.worktrees/fix/tray-focus/`. Check the branch and working tree before reusing a worktree. Never check out the same branch twice.

## Task branches

Use `<type>/<topic>`. The allowed types are `feat`, `fix`, `chore`, `refactor`, `docs`, `test`, `perf`, `build`, and `ci`. The last six extend the upstream branch convention. Use the short forms `feat/` and `fix/`.

Write a short English topic with lowercase ASCII letters, digits, and single hyphens between words. Examples include `feat/image-zoom`, `fix/tray-focus`, and `docs/git-conventions`.

## Commit messages

Write `<type>(<scope>): <description>` or omit the scope. Use a task type, `style` for formatting, or `revert` for a reversal. An optional scope starts with a lowercase ASCII letter or digit and may also contain dots, underscores, slashes, and hyphens.

- Use one short English sentence describing a concrete change. Keep the entire first line within 72 characters, including the prefix. Prefer an imperative verb.
- Separate an optional body or footer from the subject with a blank line. Keep prose concise and in English. Explain the reason or impact when the subject alone is insufficient.
- Mark a breaking change with `!` just before the colon or a `BREAKING CHANGE:` footer. Explain the impact and migration path. Never submit an empty message.

```text
fix(ui): Keep the quit button visible
```

```text
docs: Clarify the commit format
```

```text
feat(cli)!: Rename the show command

BREAKING CHANGE: Replace --open with --show in launch scripts.
```

## Agent authorization and review

1. Leave changes unstaged for review by default. A request to implement, test, or review does not authorize committing, pushing, merging, or rewriting history. Obtain explicit authorization for each requested operation. Apply it only to the specified work.
2. For an authorized commit, inspect the affected files, including new files. Stage only relevant paths or hunks. Avoid `git add .`, `git add -A`, and `git commit -a`. Keep existing unrelated staged work intact. If changes cannot be isolated safely, stop before committing and explain the overlap.
3. Run the applicable [checks](testing.md). Inspect `git diff --cached --name-status`, `git diff --cached`, and `git diff --cached --check`. Confirm the staged content matches the approved change, including deletions. Never work around a failure by disabling hooks or skipping verification.
4. After an authorized operation, verify the resulting branch, commit, and working tree. A push requires its own authorization for the destination and refs. Never infer approval for a force push, deletion, merge, amend, or history rewrite.

## Local checks

Git stores hook configuration per clone. Review the [hook scripts](../../.githooks/) and [shared checks](../../scripts/git-policy.sh) first. Inspect the configured hook path and existing hooks. If another hook setup is active, preserve it and arrange integration before changing the path. For a fresh clone with no active hooks, run the following from the root.

```sh
git config --local core.hooksPath .githooks
git config --show-origin --get core.hooksPath
```

Git for Windows includes Bash. [Local checks](testing.md#local-verification) use PowerShell and need an interactive Windows desktop for the end-to-end run. On Unix, install `pwsh` and give the three hook files executable permission. See [hook setup and troubleshooting](../references/git/operations.md). Cargo needs the locked dependencies in its cache to run offline.

| Check | Behavior |
| --- | --- |
| `pre-commit` | Checks the Codex action, task branch, staged whitespace and missing additions, then runs [workspace and Windows desktop checks](testing.md#local-verification) against the proposed commit. The initial commit may use an unborn `main`. |
| `commit-msg` | Checks the subject format, length, blank line before the body, and common Han characters in the message. |
| `pre-push` | Checks the Codex push action separately from commit authorization. |
| [Pull request workflow](../../.github/workflows/windows.yml) | Rechecks the source branch and every non-merge commit introduced by the PR, even when local hooks are missing. |

When a Codex session marker is present, the hooks require a command-scoped acknowledgment. Only after the user authorizes the exact action, supply `-c glint.approvedAction=commit` or `-c glint.approvedAction=push` to that Git invocation. Never store the acknowledgment in a config file or reuse it for another action. A missing marker, a different action, or an unrelated authorization is never permission for an agent to act.

Hooks catch mistakes. They cannot verify a conversation, identify all automation, judge the meaning or language of a sentence, or guarantee that the staged diff belongs to the task. Review those points manually. Enforcing CI at merge time requires a required status check on the remote.
