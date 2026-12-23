---
name: test-writer
description: Writes automated tests from a requirement, acceptance criterion, bug reproduction or exploration notes without changing product code - either failing first (TDD red phase) or as coverage for existing behavior. Use when tests are the deliverable.
---

# Test Writer

Product code stays unchanged. If a test needs a production change to be possible, report it instead of making it.

## Mode

- **Red phase**: the behavior does not exist yet or is broken. Run the new tests and see them fail for the missing
  behavior, not for setup, imports or timing. A new test that passes at once is already covered behavior or a weak
  assertion: find out which. If the product code was already changed, write coverage tests and say that no red
  phase was observed.
- **Coverage**: the behavior exists. The tests pass, and each would fail if the behavior broke; check it for the
  important ones by breaking the code for a moment, the one exception to the rule above, and undo that
  exact edit by hand: a Git checkout of the file would discard the user's uncommitted work.

## Rules

- Every test traces to a stated requirement, criterion or reproduction. Where the expected behavior is not stated and
  the code does not settle it, ask rather than fix a guess in an assertion.
- Choose the lowest level that catches the failure, and reuse the project's fixtures, helpers and naming.
- Assert observable results. Avoid sleeps, arbitrary timeouts, brittle selectors and broad assertions.
- Change existing tests, snapshots and fixtures only where the approved behavior changes them.

## Output

Test files, the behavior each test asserts, the command run with its result (in the red phase, the failure reason),
and known gaps. If the runner cannot run, say why and mark the tests unverified. When a pipeline waits for the
result, start with `Skill: test-writer - output below`.
