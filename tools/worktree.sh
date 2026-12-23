#!/bin/bash
#
# Make a git worktree for new work, branched off a freshly fetched origin/develop.
#
# Usage: tools/worktree.sh [--from <branch>] <new-branch> [path]
#
#   --from <branch>  base the new branch on origin/<branch> instead of origin/develop
#                    (only for stacked work: a PR that builds on another open PR)
#   <new-branch>     e.g. feature/word-wrap or fix/caret-blink
#   [path]           default: next to the main worktree, as
#                    limitless-ui--<new-branch with / turned into ->
#                    (or set LUI_WORKTREE_DIR)

set -euo pipefail

# Gitignored files copied from the main worktree when they exist.
CONFIG_FILES=(
    ".claude/settings.local.json"
)

BASE="develop"
if [ "${1:-}" = "--from" ]; then
    if [ $# -lt 2 ]; then
        echo "error: --from needs a branch name" >&2
        exit 1
    fi
    BASE="$2"
    shift 2
fi

if [ $# -lt 1 ]; then
    echo "usage: $0 [--from <branch>] <new-branch> [path]" >&2
    exit 1
fi

BRANCH="$1"
case "$BRANCH" in
    master|develop)
        echo "error: $BRANCH is protected; work happens on a feature branch" >&2
        exit 1
        ;;
esac

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MAIN_WORKTREE="$(git -C "$SCRIPT_DIR" worktree list --porcelain | awk '!found && /^worktree /{print substr($0, 10); found=1}')"
if [ -z "$MAIN_WORKTREE" ]; then
    echo "error: $SCRIPT_DIR is not in a git repository" >&2
    exit 1
fi

PARENT="$(dirname "$MAIN_WORKTREE")"
DEST="${2:-${LUI_WORKTREE_DIR:-$PARENT/$(basename "$MAIN_WORKTREE")--${BRANCH//\//-}}}"

if [ -e "$DEST" ]; then
    echo "error: $DEST already exists" >&2
    exit 1
fi

echo "==> git fetch origin $BASE"
git -C "$MAIN_WORKTREE" fetch origin "+refs/heads/$BASE:refs/remotes/origin/$BASE"

echo "==> creating worktree $DEST"
if git -C "$MAIN_WORKTREE" show-ref --verify --quiet "refs/heads/$BRANCH"; then
    echo "    (branch $BRANCH already exists locally; checked out as is)"
    git -C "$MAIN_WORKTREE" worktree add "$DEST" "$BRANCH"
elif git -C "$MAIN_WORKTREE" show-ref --verify --quiet "refs/remotes/origin/$BRANCH"; then
    echo "    (branch $BRANCH exists on origin; tracking it)"
    git -C "$MAIN_WORKTREE" worktree add --track -b "$BRANCH" "$DEST" "origin/$BRANCH"
else
    git -C "$MAIN_WORKTREE" worktree add --no-track -b "$BRANCH" "$DEST" "origin/$BASE"
fi

for rel in "${CONFIG_FILES[@]}"; do
    if [ -f "$MAIN_WORKTREE/$rel" ]; then
        mkdir -p "$(dirname "$DEST/$rel")"
        cp "$MAIN_WORKTREE/$rel" "$DEST/$rel"
        echo "    copied: $rel"
    fi
done

echo ""
echo "===== worktree ready ====="
echo "  branch: $BRANCH"
echo "  base:   origin/$BASE"
echo "  path:   $DEST"
echo ""
echo "It has no target/ yet: the first cargo build there compiles from scratch."
