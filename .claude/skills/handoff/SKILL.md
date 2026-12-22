---
name: handoff
description: Saves the state of the current session as a short handoff document in docs/handoffs/ so a new session can continue without the old context. Use when the user runs /handoff, asks to hand work over or save the session for the next one, or wants to start fresh instead of compacting the context.
---

# Handoff

## Scope

- Write one new handoff document for the current session's work, then prune old ones.
- Write only under `docs/handoffs/`. Do not continue the work, fix what is unfinished, commit, or edit `.gitignore`.
- A handoff is a temporary note. Durable decisions belong in the project's own docs or tracker: link to them.

## Prerequisites

Python 3.9 or newer (`python3 --version`; <https://www.python.org/downloads/>), standard library only. On Windows use
`python` or `py -3`.

## Procedure

Run the commands from the project root. Check the Stop Conditions before step 2; they override the steps.

1. Collect the facts: the user's goal and corrections, decisions, failed approaches and check results from this
   session; branch, commit and uncommitted files from Git, if the project uses it. If this session continued from an
   earlier handoff, carry over its decisions, rejected approaches, unfinished steps and open questions that still
   apply, because that file will be pruned.
2. Get the file path. Pass the short name and version of the model you are running as, for example `opus-5.5`, or
   `unknown` if you cannot tell:

   ```sh
   python3 .claude/skills/handoff/scripts/handoff.py path --model opus-5.5
   ```

3. Write the document to the printed path, following [assets/template.md](assets/template.md):
   - Write for a reader who has not seen this conversation: exact paths, commands, ids and error text.
   - Aim for 60 lines or fewer. Link to files, tasks and docs instead of retelling them, and leave out the session's
     history.
   - Always keep Goal, State and Next steps. Delete any other section or header line that would be empty.
   - Report only results seen in this session. Mark a check that was not run as `not run`; do not run long checks
     only to fill the document.
   - Leave out secrets, tokens and personal data. Name where a secret is stored, not its value.
   - Use the project's documentation language, default English. Keep the template's headings in English.
4. Read the document once as the next session would: the first next step must be doable from it and the files it
   links to. No `<placeholder>` may remain.
5. Prune. This keeps the 5 newest handoffs, the new one included; pass `--keep N` if the user or the
   project asks for another number:

   ```sh
   python3 .claude/skills/handoff/scripts/handoff.py prune
   ```

   It deletes permanently, judges age by the time in the file name, and ignores files not named
   `<model>_<YYYY-MM-DD>_<HH-MM-SS>.md`. Never delete other files by hand.

## Stop Conditions

- The session has no work to hand over: say so, write nothing and skip the output table.
- The goal or the next step is unclear and the conversation does not settle it: ask the user one question first.
- A command fails: report its error. If writing failed, do not prune.

## Output Contract

Report:

| Field | Value |
| --- | --- |
| Handoff | path of the new file |
| Status | in progress / blocked / ready for review |
| Pruned | deleted files, or `none` |
| Not verified | checks marked `not run`, or `none` |

End with a prompt the user can paste into a new session, in the user's language, with the path and "Next steps" unchanged:

`Read <path>, check it against the current state of the repository, then continue from "Next steps".`
