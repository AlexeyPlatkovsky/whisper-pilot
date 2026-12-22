---
name: work-with-git
description: Branch, stage, commit and push rules for a task, with commits and pushes only on the user's request. Use for any Git state change; the project's own Git rules take precedence.
---

# Work With Git

The project's instructions on branches, commits and pushes win over this skill.

## Needs the User's Word

- A commit, a push, a tag. One approval covers that operation, not later ones.
- A push to the default branch.
- Anything that can lose work or rewrite history: reset, clean, stash, restore, rebase, amend of a pushed commit, force
  push (then `--force-with-lease`, naming the remote and branch).
- Switching, merging or pulling over uncommitted changes.

## Branches

| Current branch | Task | Action |
| --- | --- | --- |
| default branch | trivial | stay |
| default branch | non-trivial | create a branch |
| work branch | related or trivial | stay |
| work branch | unrelated, non-trivial | ask |

- Start from the remote default branch after `git fetch origin`
  (`git symbolic-ref --short refs/remotes/origin/HEAD`), unless the user names another base. Without a remote, use the
  local default branch.
- Names, when the project has no scheme: `feature/`, `fix/`, `refactor/`, `chore/` or `docs/` plus a short lowercase slug.

## Commits

- Stage the task's files by name; `git add -A` sweeps in other work. Read `git diff --cached` before committing.
- The message says why the change was made.
- Look at the state after each consequential operation instead of chaining commit and push.

## Failures

Fix local causes that lose nothing (a stale ref, a missing upstream, a failing hook that found a real problem). Do not
bypass hooks. Bring conflicts, rejected pushes and authentication errors to the user with the exact message.

## Output

Branch and base, commit hash, pushed remote and branch, files left uncommitted, and any error. State it when nothing was
committed or pushed.
