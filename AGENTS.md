# WhisperPilot agent contract

## Project

WhisperPilot is a local-only macOS transcription app. Use [docs/idea.md](docs/idea.md) for
product scope and [docs/architecture.md](docs/architecture.md) for technical boundaries.

## Authority

- Answer questions, assessments, and reviews before making requested changes.
- Preserve user-authored changes. Never discard or rewrite them without explicit approval.
- Ask before destructive actions, external writes, dependency additions, or permission changes.
- Do not create, switch, merge, delete, publish, or push a branch without explicit approval.
- Commit only when the user explicitly asks. A push always needs a current explicit request.
- Keep private media, transcripts, credentials, and local settings out of commits and reports.

## Work policy

- Trivial, local, reversible work may proceed directly.
- Non-trivial product or product-documentation work requires an existing TaskPilot item.
- An explicit no-TaskPilot request waives TaskPilot workflow only for that request.
- AI-landscape maintenance is TaskPilot-exempt unless the user asks to track it.
- Resolve unclear product behavior before implementation; do not invent requirements.
- Add a focused failing test before changing non-trivial production logic.
- Finish requested changes by running affected checks and reviewing the final diff.
- Use an independent reviewer for non-trivial code and instruction-system changes.
- Check authoritative documentation after behavior, architecture, command, or UI changes.
- Every task-scoped commit includes one version bump and, for tracked work, its TaskPilot record.
- Use `minor` for small fixes and local changes (PATCH), and `major` for features or medium changes (MINOR).
- Use `release` (MAJOR) only when the user explicitly requests a release; never infer release authority.
- Change-size classification is the agent's responsibility; the hook validates the selected version transition.
- Significant transcription changes require an explicit real-Metal macOS validation result.

## Agents

Delegate bounded independent work when it saves elapsed time, token cost, or primary-context space. Prefer `explorer`
for read-heavy tracing, `unit-test-author` for already-defined unit coverage, `test-author` for Red TDD, and
`test-runner` for noisy validation. Keep requirements, integration, and conflicting writes in the primary agent.
Keep write-heavy agents sequential and give every agent an exact input and mutation boundary. Use the dedicated High
reasoning reviewers for correctness, requirements, instruction, and visual reviews. Project agents are discovered in
[.codex/agents](.codex/agents). Their files pin model and effort; override them only for a task-specific reason.

## Skills

Codex discovers project skills from [.agents/skills](.agents/skills); Claude Code reads the same ones through
`.claude/skills`. Link a new project skill there. Load only the skill whose description matches the current task.

| Need                                 | Capability                  |
| ------------------------------------ | --------------------------- |
| TaskPilot records and lifecycle      | `taskpilot-work`            |
| Requirements discovery               | `requirements-discovery`    |
| TDD and test selection               | `testing`                   |
| Documentation alignment              | `documentation-maintenance` |
| Pencil design or design/code sync    | `pencil-design`             |
| SDD document maintenance             | `sdd-docs`                  |
| Unknown bug cause                    | `bug-triage`                |
| Open decision with real alternatives | `brainstorm`                |
| Review of a diff or a set of files   | `review-code`               |
| Writing or reviewing tests           | `test-writer`, `test-review`|
| Git state changes                    | `work-with-git`             |
| Hand a session over                  | `handoff`                   |
| Hand off parts of a large task       | `soft-delegation`           |

The last five rows and `soft-dev-setup` are vendored by `agentkit sync`; refresh them there instead of editing them.
This contract overrides them. `testing` stays the source of project test rules.

## Project references

- [docs/INDEX.md](docs/INDEX.md): documentation and decision map.
- [docs/design.md](docs/design.md): UX flows, screens, and states.
- [docs/testing.md](docs/testing.md): test strategy and project quality expectations.
- [docs/development.md](docs/development.md): setup and supported commands.
- [.claude/conventions/react-tauri](.claude/conventions/react-tauri): focused runtime rules.
- [.claude/conventions/sdd-doc-set.md](.claude/conventions/sdd-doc-set.md): SDD ownership.

## Deterministic checks

Run `npm run lint:ai-instructions` after changing the active landscape. Run `npm run lint:source-size` after
structural changes; production source and documentation modules have enforced size limits. Active instruction files
must have at most 100 lines and 120 characters per line; unchanged agentkit copies are exempt.
Every ordinary task commit uses the version workflow in
`scripts/bump-version.sh`; the pre-commit hook enforces the staged transition.
