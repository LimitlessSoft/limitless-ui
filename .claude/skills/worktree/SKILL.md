---
name: worktree
description: Create a git worktree off origin/develop for new work on limitless-ui, work and commit in it, open the PR into develop, and clean it up. Use whenever work that changes files starts, or when the user mentions worktrees, branches or PRs.
allowed-tools: Bash, Read, Edit, Write, Glob, Grep
---

# Worktree

**Every change starts in its own worktree.** The main checkout (`~/source/limitless-ui`, the
first entry in `git worktree list`) keeps whatever the user has in progress; never edit it.
Questions and investigations that change no files don't need one.

## Branches

| Branch | How it changes |
|---|---|
| `develop` | Day-to-day development. **Only through a PR**, and `CI OK` must pass. |
| `master` | Stable; GitHub default, nightly benchmarks run on it. **Only through a PR from `develop`**: the `from-develop` check (`.github/workflows/pr-source.yml`) fails any other source, and `CI OK` must pass. |
| `release/*` | Releases, cut from `master`. |
| `feature/<slug>`, `fix/<slug>` | Your work. Branched off `origin/develop`, PR back into `develop`. |

`develop` and `master` refuse direct pushes, force pushes and deletion (repository rulesets). Never
try to get around them.

## Create

```bash
tools/worktree.sh feature/<slug>
```

It fetches `origin/develop`, branches from it, copies `.claude/settings.local.json`, and prints the
path: `~/source/limitless-ui--feature-<slug>`. Then call `EnterWorktree` with that `path` and do
everything from there.

`--from <branch>` (first argument) bases the new branch on `origin/<branch>` instead: only for
work that builds on another open PR, whose PR then targets that branch.

A fresh worktree has no `target/`, so its first `cargo build` compiles everything from scratch.

## Work

In a worktree session keep Bash commands plain, so they can be shown to stay inside it: no `cd`
elsewhere, no `git -C` into another checkout, one git command per call. Write files with
Write/Edit. Before committing, run what CI runs for the change: `cargo build --examples --benches`,
`cargo test --workspace` (or `cargo nextest run --workspace`), `cargo test --features png --lib` when
images are touched.

## Commit, push, PR

Commit on the feature branch in the worktree. Push and open the PR **only when the user asks**:

```bash
git push -u origin feature/<slug>
gh pr create --base develop --head feature/<slug> --title "..." --body "..."
```

Body: one to three plain sentences on what changed. Never merge a PR yourself, and never open one
into `master` from anything but `develop`.

**Promoting to master** (only when the user asks): `gh pr create --base master --head develop`.
List what it carries (`git log --oneline origin/master..origin/develop`) in the report.

## Fixes after review

Keep the worktree. Fix there (`EnterWorktree` with its path in a new session), commit, push: the
open PR updates itself.

## Clean up

Only when the PR is merged or the user drops the work, never while the changes may still be wanted:

```bash
git worktree remove ~/source/limitless-ui--feature-<slug>   # --force only if the user accepts losing uncommitted work
git branch -d feature/<slug>
```

Call `ExitWorktree` with `keep` first if the session is inside it. `git worktree prune` clears
entries whose folder was deleted by hand.
