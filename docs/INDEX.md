# Documentation Index

Live map of the docs tree and decision log. Lookup aid only — no routing,
gates, or behavioral rules. Rebuilt by `sdd-index-sync` after any doc change.

The two tables below sit inside generated `begin`/`end` marker comments. The
sync owns which rows exist — keyed by filename and ADR ID — and re-derives the
key cell. Every other cell is hand-written and carried across a rebuild
byte-identically, and text outside the markers is never touched. Full
contract: `.claude/skills/sdd-index-sync/SKILL.md`.

**Tier:** Standard
**Docs root:** `docs/`

## Documents

<!-- sdd-index-sync:begin documents -->

| Document          | Owns                                                                                                 | Read when                                         |
| ----------------- | ---------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| `idea.md`         | Problem, users, value, scope, non-goals, principles, success signals                                 | You need project intent or scope boundaries       |
| `architecture.md` | Architecture map and routing to functional technical boundaries                                      | You need to locate the owning architecture area   |
| `architecture/`   | Functional architecture: Transcription, Meeting, Recorder, local AI, platform, desktop/privacy/build | You need technical constraints for a feature area |
| `design.md`       | Product/UX design: two-pane shell, header, info bar, transcript, MFU panel, Settings, states         | You need UX flows or view states                  |
| `testing.md`      | Test strategy, levels, running scenarios, coverage, quality gates                                    | You need how quality is verified                  |
| `roadmap.md`      | Version milestones v1.30–v1.50 and capability sequencing                                             | You need the release plan or priorities           |
| `glossary.md`     | Domain vocabulary (Transcription, Meeting, Recorder, library, diarization, …)                        | You hit an unfamiliar term                        |
| `development.md`  | Developer guide: prerequisites, build/dev/test commands, project layout                              | You need to build or run WhisperPilot from source |
| `designbook.md`   | UI design contract: design tokens (source of truth `src/tokens.css`), themes, component patterns     | You do UI work and need tokens or patterns        |
| `decisions/`      | One ADR per significant decision (rationale)                                                         | You need why a choice was made                    |

<!-- sdd-index-sync:end documents -->

## Decision Log

<!-- sdd-index-sync:begin decisions -->

| ADR     | Title                                                                                                       | Status                                                                                                                                                                  |
| ------- | ----------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ADR-001 | Standalone app, separate from VoicePilot                                                                    | accepted                                                                                                                                                                |
| ADR-002 | Offline full-file (batch) Transcription, not live capture                                                   | partially superseded by ADR-014 (app-wide scope boundary only; the full-file batch decision and its accuracy rationale for Transcription stand)                         |
| ADR-003 | Whisper large-v3-turbo on Metal for transcription                                                           | accepted                                                                                                                                                                |
| ADR-004 | ffmpeg as the single audio/video ingestion path                                                             | superseded by ADR-023                                                                                                                                                   |
| ADR-005 | sherpa-onnx for speaker diarization                                                                         | superseded by ADR-024                                                                                                                                                   |
| ADR-006 | llama.cpp + Qwen2.5 for local summarization                                                                 | superseded for model selection by Phase 3 local-LLM qualification; local llama.cpp engine retained                                                                      |
| ADR-007 | Russian-first, English added later (auto-detect option)                                                     | partially superseded by ADR-012 (language mechanism only; Russian-first focus stands)                                                                                   |
| ADR-008 | Persisted Transcription library (SQLite), reference-only audio, auto-save                                   | accepted                                                                                                                                                                |
| ADR-009 | Structured MFU (full set), editable                                                                         | accepted                                                                                                                                                                |
| ADR-010 | Two-pane Transcription workspace shell with manual Transcribe/MFU triggers                                  | accepted                                                                                                                                                                |
| ADR-011 | Settings: in-app model management, theming, i18n, English-default UI                                        | accepted                                                                                                                                                                |
| ADR-012 | Transcription language is always auto-detected, never chosen (supersedes ADR-007 on the language mechanism) | accepted                                                                                                                                                                |
| ADR-013 | Isolate the diarization engine in a child process                                                           | accepted                                                                                                                                                                |
| ADR-014 | Meeting live capture coexists with Transcription's batch-accuracy pipeline                                  | accepted                                                                                                                                                                |
| ADR-015 | Live translation reuses the summary LLM and runs concurrently on a single-flight queue                      | partially superseded by ADR-016 (translation-unit granularity only; engine reuse, single-flight concurrency, target languages, and the persistence-reuse concept stand) |
| ADR-016 | Live translation moves from paragraph-unit to rolling per-window translation                                | accepted                                                                                                                                                                |
| ADR-017 | Recorder retains recoverable local audio                                                                    | accepted                                                                                                                                                                |
| ADR-018 | Native floating bubble and qualified GGUF profiles                                                          | accepted                                                                                                                                                                |
| ADR-019 | Capability-aware ASR with one shared Qwen3-ASR GGUF selection                                               | accepted                                                                                                                                                                |
| ADR-021 | Local-only runtime; model download is the sole network path                                                 | accepted                                                                                                                                                                |
| ADR-022 | GigaAM v4 as an optional Russian/English ASR engine                                                         | accepted                                                                                                                                                                |
| ADR-023 | macOS decodes media files, ffmpeg is a fallback                                                             | accepted                                                                                                                                                                |
| ADR-024 | speakrs finds the speakers                                                                                  | accepted                                                                                                                                                                |

<!-- sdd-index-sync:end decisions -->

## Traceability

Feature-level tracking — requirements, tasks, scenarios, and their status —
lives in TaskPilot (project key **WP**), not in `docs/`. This index maps
documents and decisions only; it does not attempt feature-to-milestone
traceability.
