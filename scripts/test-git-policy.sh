#!/usr/bin/env bash
# Run from the repository root. No refs, files, or configuration are changed.
set -euo pipefail
policy=scripts/git-policy.sh

reject() {
    local output
    if output=$("$@" 2>&1) || [[ $output != *'Glint:'* ]]; then
        printf 'Expected a policy rejection from %s, got %s\n' "$*" "$output" >&2
        exit 1
    fi
}

for branch in feat/image-zoom fix/tray-focus docs/git-conventions ci/windows-2025; do
    bash "$policy" branch "$branch"
done
for branch in main feature/trim fix/Uppercase fix/tray--focus feat/-zoom docs/a/b ''; do
    reject bash "$policy" branch "$branch"
done

bash "$policy" message <<< 'fix(ui): Restore tray focus'
bash "$policy" message <<< 'docs: Clarify the commit format'
bash "$policy" message <<< $'feat(cli)!: Rename the flag\n\nBREAKING CHANGE: Use --show.'
printf -v limit 'fix: %067d' 0
limit=${limit%0}x
bash "$policy" message <<< "$limit"
reject bash "$policy" message <<< "${limit}x"
for subject in '' 'Update stuff' 'fix: ' 'fix:  Two spaces' 'fix(ui): 123' 'bad: Change' 'fix(): Change'; do
    reject bash "$policy" message <<< "$subject"
done
reject bash "$policy" message <<< $'docs: Update\nMissing blank line'
reject bash "$policy" message <<< $'fix(ui): Update \u754c\u9762'
reject bash "$policy" message <<< $'fix(ui): Update labels\n\n\u754c\u9762'

export CODEX_THREAD_ID=policy-test
reject bash "$policy" pre-push
reject git -c core.hooksPath=.githooks -c glint.approvedAction=commit hook run pre-push
git -c core.hooksPath=.githooks -c glint.approvedAction=push hook run pre-push
reject git -c core.hooksPath=.githooks -c glint.approvedAction=push hook run pre-commit
printf 'Git policy tests passed.\n'
