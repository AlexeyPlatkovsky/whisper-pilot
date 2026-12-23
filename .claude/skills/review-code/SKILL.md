---
name: review-code
description: Read-only review of a diff, branch, patch or set of files for defects and risks, reported by severity with file and line. Use to evaluate changes without fixing them.
---

# Review Code

Read-only: no edits, staging or commits. If no scope is given, review the current branch against its base plus
uncommitted work, and say so.

- Judge against the project's own architecture docs, conventions and contracts, not general taste.
- Look first for wrong behavior, regressions, data loss, security, broken public contracts or compatibility, then for
  tests that would pass on broken code, then for coupling, needless complexity and duplication that will cause drift.
- Read the callers of changed code, not only the diff. Read a changed file over about 400 lines as a whole: a class that
  collects unrelated jobs, or objects created on a hot path, does not show in any single diff.
- Confirm a suspected defect before reporting it: trace the path or run a check. Keep what you could not confirm apart,
  as a risk or a question.
- Formatting and style preferences are not findings. An empty review is a valid result.

## Output

Findings first, by severity: **Blocking** (fix before handoff), **Non-blocking**, **Questions**. Each has the file and
line, what goes wrong in which situation, and the likely fix. Then what was reviewed and what stays unverified.
When a pipeline waits for the result, start with `Skill: review-code - output below`.
