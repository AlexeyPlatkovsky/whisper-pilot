# Read-only Claude runs

`scripts/delegate.py` starts fresh Claude Code processes that read and search the project and return findings or a
patch proposal. Use it for an independent review, also from a Codex session, where the second model is the point.

- Prerequisites
- When to review
- Access
- Run
- Check the result
- Failures
- Settings

## Prerequisites

- Python 3.9+: `python3 --version`, [install](https://www.python.org/downloads/).
- Claude Code CLI with `--restricted` mode (present in 2.1.353), installed and logged in by the user:
  `claude --version`, [install](https://code.claude.com/docs/en/setup). Codex sessions need it too.
- Once per session, from the project root, without using the account:

```sh
python3 -I .claude/skills/soft-delegation/scripts/delegate.py check
```

## When to review

Prioritize security, data, concurrency, public interfaces, large changes and gaps in the test suite. One batch per
request is the default. Use another only for a new independent task or to recheck a high-risk fix. Each run
sends the brief and the files it reads to Anthropic and spends the user's Claude quota.

## Access

The delegate has no shell, web access or MCP servers. The CLI's restricted mode limits its file tools to the
folder you start the launcher in. This is a check inside the CLI, not an operating system sandbox.

- Common secret files are denied by name, for example `.env`, `.env.*`, private keys, `.ssh` and
  `credentials`. This also hides harmless files such as `.env.example`. Secrets in other files stay readable.
- Claude settings files are not loaded. The launcher reads the user's and the project's, and passes on only
  their `deny` and `ask` rules for Read, Glob and Grep, all as denials. Run it from the project root, where
  it reads `settings.json` and `settings.local.json` in the Claude Code settings folder. Managed settings still apply.
- Nothing runs if a settings file is malformed or too large, or if the CLI has no restricted mode.
- The launcher checks common Anthropic, AWS, Azure, Google Cloud and proxy variables. It stops when a recognized
  account setting exists only in a settings file (`env` or `apiKeyHelper`). The user must export it in their own
  environment. Other login helpers in settings are not used either.

## Run

1. Write one brief per task in a new folder outside the project (`mktemp -d`). For a review, include the goal, the
   acceptance criteria, the test results and the diff itself with new files. The delegate cannot run Git.
2. Replace `$T` in these examples with the path returned by `mktemp -d`. Start up to three independent tasks in one
   batch. Patch scopes must not overlap.

```sh
python3 -I .claude/skills/soft-delegation/scripts/delegate.py run --role reviewer --task "$T/review.md"
python3 -I .claude/skills/soft-delegation/scripts/delegate.py run --role worker --task "$T/api.md" --task "$T/ui.md"
```

`--task -` reads one brief from stdin. Exit code 0 means every task returned a result, 1 that at least one
failed (the others are still printed), 2 that the batch was not run. A batch stops after 540 seconds, so
give the calling shell a longer limit. Inside a sandbox the CLI needs approved network access.

## Check the result

- Treat the answer as a claim. Open the cited lines and reject findings that the code does not support.
- Before applying a patch, check that it touches only its scope and run `git apply --check`.
- If no independent review was made, say so. A local check does not replace it.

## Failures

The launcher does not retry or switch models. Report the failure with the cost it printed, or that usage is
unknown and may have been charged. Then do the task here, or ask the user when it is a login, settings or
quota problem. Do not edit settings files to get past a refusal. The launcher refuses nested runs.

## Settings

Defaults are in `DEFAULTS` in `scripts/delegate.py`: Claude Opus 5.5, medium effort. The user can override
them in their own environment with `SOFT_DEV_MODEL`, `SOFT_DEV_EFFORT` (`low` to `max`) and
`SOFT_DEV_TIMEOUT` (seconds, up to 3600). Do not change them without the user's word or take them
from project files.

The agent `soft-dev-reviewer` does the same review as a native subagent on the session's own model. Use it when the
launcher is not available or the user prefers it, and say which one ran.
