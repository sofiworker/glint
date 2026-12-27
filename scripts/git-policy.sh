#!/usr/bin/env bash
# Shared by Git for Windows and the pull request workflow.
set -euo pipefail
export LC_ALL=C.UTF-8

fail() {
    printf 'Glint: %s\nSee docs/development/git-conventions.md.\n' "$1" >&2
    exit 1
}

types='feat|fix|chore|refactor|docs|test|perf|build|ci'
branch_pattern="^($types)/[a-z0-9]+(-[a-z0-9]+)*$"
subject_pattern="^($types|style|revert)(\([a-z0-9][a-z0-9._/-]*\))?!?: [^[:space:]].*$"
han=$'[\u3400-\u9fff\uf900-\ufaff]'

check_branch() {
    [[ $1 =~ $branch_pattern ]] || fail 'Use a task branch such as fix/tray-focus.'
}

check_message() {
    local subject line
    IFS= read -r subject || [[ -n $subject ]] || fail 'Empty commit message.'
    [[ $subject =~ $subject_pattern && $subject == *': '*[a-zA-Z]* ]] ||
        fail 'Use a short English subject such as fix(ui): Restore tray focus.'
    (( ${#subject} <= 72 )) || fail 'Keep the complete subject within 72 characters.'
    [[ ! $subject =~ $han ]] || fail 'Write the commit subject in English.'
    if IFS= read -r line || [[ -n $line ]]; then
        [[ -z $line ]] || fail 'Separate the subject and body with a blank line.'
    fi
    while IFS= read -r line || [[ -n $line ]]; do
        [[ ! $line =~ $han ]] || fail 'Write the commit body and footers in English.'
    done
}

check_agent_action() {
    # An explicit per-command acknowledgement catches accidental agent operations.
    # Hooks cannot authenticate a conversation or identify every automation tool.
    [[ -n ${CODEX_THREAD_ID:-}${CODEX_SESSION_ID:-}${CODEX_CI:-} ]] || return 0
    local approval
    approval=$(git config --show-scope --get glint.approvedAction || true)
    [[ $approval == command$'\t'"$1" ]] ||
        fail "Codex needs explicit user authorization for this $1."
}

case ${1:-} in
    pre-commit)
        check_agent_action commit
        branch=$(git branch --show-current)
        if [[ $branch != main ]] || git rev-parse --verify --quiet HEAD >/dev/null; then
            check_branch "$branch"
        fi
        git diff --cached --check
        # A staged addition survives a later deletion from the working tree.
        git diff --cached --no-renames --name-only --diff-filter=A -z |
            while IFS= read -r -d '' path; do
                [[ -e $path || -L $path ]] || fail "Staged addition missing on disk: $path"
            done
        ;;
    commit-msg)
        git stripspace --strip-comments < "$2" | check_message
        ;;
    pre-push)
        check_agent_action push
        ;;
    pull-request)
        check_branch "$2"
        commits=$(git rev-list --no-merges "$3..$4")
        for sha in $commits; do
            printf 'Checking %s\n' "$sha"
            git show -s --format=%B "$sha" | git stripspace | check_message
        done
        ;;
    branch) check_branch "$2" ;;
    message) check_message ;;
    *) fail 'Unknown Git policy check.' ;;
esac
