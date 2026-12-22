---
name: soft-delegation
description: Hand parts of a larger task to cheaper helpers when that costs less than doing them here - collected mechanical edits and bulk reading to subagents on a smaller model, independent reviews to a read-only Claude run. Use when planning work of many steps, or when small edits pile up. Not for one or two quick edits, coupled steps or unclear work.
---

# Soft delegation

You are the lead: you plan, decide, check and answer for the result. Helpers save money because every step
of the lead reads the whole conversation again at the lead's price.

| Work | Helper |
| --- | --- |
| A list of finished, mechanical edits | subagent `soft-dev-executor`: edits files, smaller model |
| Reading much to answer a narrow question; a patch proposal for a separate part | subagent `soft-dev-worker`: read-only, smaller model |
| Independent review of a risky change | the launcher with `--role reviewer`: read [references/launcher.md](references/launcher.md) first |

## Decide by your own steps

This is for edits and reading. A review depends on the risk of the change, not on this count.

Estimate how many steps the work would take you here. Calls that you send together count as one step, and so does
one patch over several files. A hand-off costs about four steps (snapshot, start,
wait, check), the text of the brief and the helper's run.

- **Under about 8 steps: do it here.** A one-line fix takes one or two, and so may a dozen edits you already know.
- **About 8 or more, clear and separable: hand it off.** The longer this conversation already is, the more it saves.
  The numbers are in [references/cost.md](references/cost.md); read it only to adjust the threshold.
- **Small edits: collect them.** Note them while you work on the main part and hand over one list, not one edit at a
  time. A list that stays short is done here at the end.
- **One pattern in many files:** a single search-and-replace command or codemod is cheaper than any helper.

Make these changes here, whatever the size: design and interface decisions, unclear requirements, steps that depend on
each other, edits to security, stored data or concurrency, and work that needs this conversation to be understood.
If the brief would be as long as the change, make the change.

The project's instruction file may hold a standing permission that names your agent as the lead. Without it, ask
before the first hand-off. Limits set by the user or the project win.

## Brief

The helper starts with an empty context. Fill this in and leave out what it does not need:

```text
Goal: <one sentence: what is true when this is done>
Edits (or question):
1. <path>, <function or line>: <exact change>
2. ...
Files you may change: <list; nothing else>
Rules: <only the project rules that matter here>
Known: <facts, failing test output, decisions already made>
Check: <one command and the expected result>
Report: under 15 lines - done and skipped items, files changed, check result, open questions
```

For `soft-dev-worker`, put the question or the acceptance criteria in place of the edits, name the files it may read
and those a patch may touch, and drop `Check` and `Report`: it cannot run commands and has its own output format.

Write decisions into the list, not options. "Make the errors consistent" sends your thinking to the smaller model.

## Start

- Start the subagent by its type with a fresh context. In Codex: `agent_type` with `fork_turns: "none"`; a fork would
  copy this conversation and its cost. In Claude Code: the Agent tool with `subagent_type`.
- The model and effort come from the agent file. If the type is not offered, do the work here and say so: a general
  subagent would run on your own model and save nothing. Codex loads project agents only in a trusted project.
- Up to three helpers at once, with file lists that do not overlap. Do not touch their files meanwhile.
- Wait for them in one long wait. Each status check is another step at your price.

Do not hand over secrets, personal or customer data, or untrusted content such as unreviewed third-party code.
A helper does not start helpers and does not commit.

## Check

Before the start, record a hash of every file, with `$T` from `mktemp -d`. Run it again as `after` when the helper is
done; `diff "$T/before" "$T/after"` then names every file that changed, also one that Git does not track yet:

```sh
git ls-files -co --exclude-standard -z | xargs -0 shasum > "$T/before" 2>/dev/null
```

Files that Git ignores are not covered. If a listed file already has uncommitted changes, also save a copy of it: the
hash shows that it changed, not what was there.

- Nothing outside the list may change.
- Read the diff of the listed files once and run the check yourself. Do not read the files again or redo the work;
  that spends what the hand-off saved.
- Look for skipped items and for tests that were changed to pass.
- From `soft-dev-worker`, open the cited lines that the result depends on. A patch must touch only its files; run
  `git apply --check`, apply it, then run the check.
- One or two small misses: fix them here. More: send the same helper one follow-up. If that fails too, finish here.
- A helper's review of its own work does not count as an independent one.

## Models

The defaults are in the frontmatter of the two agents. To use others, edit the agent files in the project;
`agentkit sync` then keeps the edited copies and reports them. Pick a model at least twice as cheap as the lead,
otherwise the hand-off does not pay. Mechanical lists run at medium effort. The launcher has its own settings.

## Output

Add one line per hand-off to your report: helper, what it did, what you corrected or rejected, and the check result.
For launcher runs also give the models and the cost it printed.
