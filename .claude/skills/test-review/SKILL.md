---
name: test-review
description: Read-only review of tests - do they protect the behavior they claim, what is missing, what will be flaky. Use after the first tests pass and before handoff, or when a suite is distrusted.
---

# Test Review

Read-only: recommend, do not edit tests, product code or expectations. Read the code under test together with the
tests, and take the current pass or fail result from a run, not from a claim.

Check, in this order:

- **Protection**: would the test fail if the behavior broke? Look for assertions on mocks, tautologies, swallowed
  errors, snapshots nobody reads, and conditions that skip the assertion.
- **Gaps**: error paths, boundaries, permissions, empty and repeated input, and the regression that started the work.
- **Flakiness**: time, order, randomness, network, shared files or state, sleeps.
- **Level**: a rule tested through the UI, or an integration hidden behind mocks.
- **Upkeep**: setup or helpers that hide what is tested; a break with the project's conventions.

Report duplication only where it hides behavior or will drift.

## Output

Findings by priority, each tied to a test and line or to a missing behavior, with defects kept apart from risks.
Recommended additions name the scenario and the expected assertion. Then the run result used and the gaps that
remain. When a pipeline waits for the result, start with `Skill: test-review - output below`.
