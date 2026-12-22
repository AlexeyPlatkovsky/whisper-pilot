---
name: soft-dev-setup
description: Turn automatic delegation on or off for a project by adding or removing a short standing permission in the instruction files of Codex and Claude Code. Use once after installing the soft-dev bundle, after updating it, to change the covered agents, or before uninstalling it. Not for running a delegated task.
---

# Soft-dev setup

The script manages one marked section per instruction file. Everything outside the markers stays byte for byte.

## Prerequisites

- Node.js 20+: `node --version`, [install](https://nodejs.org/en/download).
- The bundle in the project: `agentkit sync soft-dev`.
- For the review launcher, Python 3.9+ and a logged-in Claude Code CLI; see the `soft-delegation` skill. The subagents
  need neither.

## Turn on

Run from the project root. The first command only shows the change:

```sh
node .claude/skills/soft-dev-setup/scripts/setup.mjs
node .claude/skills/soft-dev-setup/scripts/setup.mjs --apply
```

Show the user the preview and apply after their confirmation: without asking each time, the section lets
subagents edit project files with the session's permissions and quota, and lets review runs spend their Claude quota and
send task content to Anthropic.

- Both agents are covered by default. `--provider codex` or `--provider claude` covers one and removes the
  section from the other.
- Each section names the lead agents it applies to. With Codex only, Claude Code may still read the section
  through an `@AGENTS.md` import, but the text gives it no permission.
- If the Claude file already imports `@AGENTS.md` and both are covered, one section in `AGENTS.md` serves both.
- After an update, read the existing managed section for its authorized lead agents. Repeat preview
  and apply with the same provider selection. Retain a single-provider flag even if both copies exist.
  Do not expand authorization without user approval. Without a change the script writes nothing.

Then start a new agent session, because instruction files are read at session start. If the user wants the review
launcher, also run its `check` command from `references/launcher.md` of the `soft-delegation` skill. A failed check
does not affect the subagents.

## Turn off

Remove the section before the skills, while the script is still there:

```sh
node .claude/skills/soft-dev-setup/scripts/setup.mjs --remove
node .claude/skills/soft-dev-setup/scripts/setup.mjs --remove --apply
agentkit sync --remove soft-dev
```

A file is deleted only if the script created it and nothing else was added.

## Refusals

The script checks both files before it writes either. It stops on symlinks, hard links, text that is not UTF-8
and a section that was edited by hand. Show the user the message and let them decide; do not edit the markers
to get past it. If one file is a symlink to the other, a regular Claude file with the line `@AGENTS.md` does the
same job.

## Output

Report the files changed, the agents covered, the `check` result if it ran, and anything left for the user to do.
