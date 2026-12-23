# Platform architecture

Part of the [architecture map](../architecture.md). Covers settings, model
management, export, and the IPC surface.

## Settings & Model Management (`settings.rs`, `models/`) — M2 beta, M3 release

Settings live in a small **key–value store** in the app support directory
(theme, `ui_language`, one shared active ASR model, task-specific diarization
and text models, export file type, the
WP-88 `status_colors` JSON mapping of each configurable status to an opaque
`#RRGGBB` color, the WP-96 `mfu_panel_meeting`/`mfu_panel_streaming`
booleans — one independent key per screen, each defaulting to `true`, gating
only that screen's MFU panel visibility, never Craft MFU itself), applied
immediately and across restarts. A field this version cannot use falls back to
its default alone. A damaged file is renamed to `settings.broken-<time>.json`
and the app says so once; a file that cannot be read is never overwritten. The
React layer owns **theming** (light /
dark / system, plus release themes) and **i18n** (English default, release
languages); the OS scheme drives the _System_ theme.

`models/` manages a **fixed, app-defined catalog** of the model(s) each task
needs (transcription = Whisper plus optional Qwen3-ASR 1.7B GGUF or GigaAM v4,
diarization = sherpa-onnx segmentation +
selectable embedding, MFU = llama/Qwen at M3). **Download** fetches from a
known URL, streams progress, and marks a model ready only after **SHA
verification**; **Delete** removes the local file. A task whose required model
is absent is disabled or degrades (Transcription requires the complete,
currently selected local ASR bundle and never silently falls back; GigaAM v4
carries the Recommended badge for its results on the
[public test sets](../validation/gigaam-v4-qualification.md), while Whisper
remains the default because it covers other languages;
diarization degrades per F002-R7). `active_model.transcription` selects one
local ASR for Transcription, Meeting, and Recorder work. Diarization has its own
multi-entry selection (WP-52): its catalog
entry already holds one shared segmentation asset plus multiple
independently-downloadable embedding variants (CAM++, TitaNet-large), addressed
by a synthetic `"diarization-<variant>"` id, with an `active_model.diarization`
setting selecting which embedding is Active (or `"none"` to skip diarization
entirely — the default for every user, including those upgrading from before
this selection existed). This supersedes the earlier "manual model placement /
deferred model management" detail.

Local text models now expose explicit profiles while retaining one execution
stack. Qwen3.5 4B Q4_K_M is the recommended **Fast** profile for fresh installs;
Qwen3.8 9B Q6_K and Gemma 4 12B QAT Q4_0 are opt-in **Quality** profiles. The
previous Qwen3 file remains a valid Legacy selection and no upgrade downloads
a replacement. Catalog metadata owns each model's profile, context,
sampling, prompt protocol, minimum-memory guidance, license label, exact file
size and SHA-256. `LlmRuntime` continues to serialize work through its bounded
priority queue and caches only the exact selected file fingerprint.

Qwen3.5/Qwen3.8 use pinned ChatML with `/no_think` plus a completed empty-think
assistant prefill. Gemma 4 uses the canonical no-thinking `<|turn>` protocol
from its pinned GGUF metadata because the compact llama.cpp C template renderer
does not execute that model's full Jinja. All result paths strip reasoning,
channel, fence and end-of-turn syntax. MFU accepts string/array/object field
forms but normalizes them back to the existing five-string DTO and stops on the
first balanced JSON object. Translation and polishing reject destructive length,
language, number and identifier changes. The qualification evidence and exact
hardware results are in `validation/phase-3-llm-qualification.md`.

A server that stays silent for a minute ends the download with an error.
Large downloads are restart-safe: a valid `.part` length is retained after a
network failure, free space is checked against only the remaining bytes, HTTP
Range resumes the transfer, and only a matching final SHA is atomically renamed
into place. Oversized or hash-mismatched partials are removed.

## Export

The text is rendered in the front end and written by the generic
`save_text_dialog(content, default_name)` command, which does not know the
format. All three modes share `src/export.ts` and the persisted
`export_file_type` setting (Settings → Export):

| Value        | Content                                                                     |
| ------------ | --------------------------------------------------------------------------- |
| `plain_text` | The transcript as the screen shows it                                       |
| `markdown`   | A title heading, the transcript and the filled MFU sections                 |
| `srt`, `vtt` | Subtitles: the original phrases with their times, and the speaker's changes |

Each mode prepares an `ExportDocument`: a title, the text, the MFU and the
timed phrases. A Transcription has one line for each speaker block (`Name:
text`, with times in Markdown). A Meeting and a recording have paragraphs, or
the accepted Prettify text instead; while Live Translation is on, a Meeting's
paragraphs are followed by their translations. `[unavailable]` marks a phrase
that could not be decoded, as on the screen, and is left out of subtitles.

Subtitles need shorter pieces than the blocks on the screen, which can last for
minutes. A Transcription therefore takes the stored rows
(`list_transcript_phrases`), and `src/subtitles.ts` cuts every phrase longer
than 84 characters at punctuation or a space, sharing its time among the parts
by length: words have no times of their own.

Copy (`src/CopyButton.tsx`) puts the same rendering on the clipboard, or the
plain text when the format is a subtitle one. It calls
`navigator.clipboard.writeText` directly and confirms with a checked button and
a "Copied" toast for about 2.5 seconds. File names keep letters of any language
and lose only what a file name cannot hold.

## IPC Contract

| Command                                                                                            | Purpose                                                                                                                                                                                                                                                                                                                                          | Milestone             |
| -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------- |
| `open_file_dialog(extensions)`                                                                     | Pick a source audio/video file                                                                                                                                                                                                                                                                                                                   | M1                    |
| `collapse_to_bubble()` / `restore_main_from_bubble()`                                              | Transition between the main window and the native Recorder bubble while preserving a recoverable visible window and restoring the main window at the bubble position                                                                                                                                                                             | WP-110                |
| `set_bubble_always_on_top(value)`                                                                  | Apply and persist the bubble's Over All behavior, including visibility across macOS workspaces                                                                                                                                                                                                                                                   | WP-110                |
| `create_meeting()`                                                                                 | Create an empty Transcription; returns its id (legacy command name)                                                                                                                                                                                                                                                                              | M2                    |
| `set_meeting_source(id, path?)`                                                                    | Attach or detach the source file for a Transcription (legacy command name)                                                                                                                                                                                                                                                                       | M2                    |
| `transcribe_meeting(id)`                                                                           | Process the attached file, emit `transcription_progress`, then diarize it; no language argument — it is always detected (ADR-012). The invoke resolves when the run finishes.                                                                                                                                                                    | M2                    |
| `list_meetings()`                                                                                  | Transcriptions list (summaries; legacy command name)                                                                                                                                                                                                                                                                                             | M2                    |
| `open_meeting(id)`                                                                                 | Full Transcription item (segments, MFU, meta)                                                                                                                                                                                                                                                                                                    | M2                    |
| `rename_meeting(id, title)` / `delete_meeting(id)`                                                 | Library management                                                                                                                                                                                                                                                                                                                               | M2                    |
| `clear_meeting(id)`                                                                                | Clear Transcription segments and MFU while retaining the library item and attached source                                                                                                                                                                                                                                                        | M2                    |
| `update_segment(meeting, seg, text)` / `update_mfu(meeting, MFU)`                                  | Auto-saved edits                                                                                                                                                                                                                                                                                                                                 | M2/M3                 |
| `name_speaker(id, speaker_id, name)`                                                               | Name a speaker of the current transcript; an empty name restores the number. Stored with the order of speaker turns it was given for                                                                                                                                                                                                             | —                     |
| `search_library(library, query)`                                                                   | Ids of the items of one mode whose text contains the query (`library_search.rs`)                                                                                                                                                                                                                                                                 |
| `list_transcript_phrases(id)`                                                                      | The transcript in the pieces it was decoded in, for subtitles                                                                                                                                                                                                                                                                                    | —                     |
| `save_text_dialog(content, default_name)`                                                          | Let the renderer export prepared transcript or MFU text through the native save dialog                                                                                                                                                                                                                                                           | M2                    |
| `diarize_meeting(id)`                                                                              | Produce + merge speaker turns                                                                                                                                                                                                                                                                                                                    | M2                    |
| `get_settings()` / `set_setting(key, value)`                                                       | Read/update settings (theme, ui_language, active model)                                                                                                                                                                                                                                                                                          | M2                    |
| `list_task_models()`                                                                               | Per-task model catalog with download state                                                                                                                                                                                                                                                                                                       | M2                    |
| `download_model(id)` / `delete_model(id)`                                                          | Fetch (SHA-verified, progress) / remove a model                                                                                                                                                                                                                                                                                                  | M2                    |
| `generate_mfu(id)`                                                                                 | Generate structured MFU (Create MFU)                                                                                                                                                                                                                                                                                                             | M3                    |
| `create_streaming_session()`                                                                       | Persist a stopped Meeting library item without starting system-audio capture                                                                                                                                                                                                                                                                     | WP-68                 |
| `list_streaming_sessions()`                                                                        | Meetings list (summaries; legacy command name)                                                                                                                                                                                                                                                                                                   | WP-68                 |
| `open_streaming_session(id)`                                                                       | Full Meeting (all decoded windows)                                                                                                                                                                                                                                                                                                               | WP-68                 |
| `rename_streaming_session(id, title)` / `delete_streaming_session(id)`                             | Meeting library management, mirroring Transcription's                                                                                                                                                                                                                                                                                            | WP-68                 |
| `clear_streaming_session(id)`                                                                      | Clear a stopped Meeting's transcript, translations, MFU and accepted Prettify result while retaining its library row                                                                                                                                                                                                                             | WP-68                 |
| `update_streaming_window(id, window_index, text)` / `update_streaming_mfu(id, mfu)`                | Save a corrected phrase or MFU of a stopped Meeting; a corrected phrase drops an accepted Prettify text                                                                                                                                                                                                                                          | —                     |
| `set_streaming_translation_enabled(id, enabled)`                                                   | Persist the Live Translation switch's on/off state for a session, best-effort (WP-96 toggle pattern)                                                                                                                                                                                                                                             | WP-101                |
| `set_streaming_translation_target_language(id, target_language)`                                   | Persist the session-scoped `"en"`/`"ru"` target used to reopen the correct translation column                                                                                                                                                                                                                                                    | WP-115                |
| `start_streaming_session()`                                                                        | Starts the selected local ASR (Whisper, Qwen3-ASR or GigaAM) on system audio and returns once capture starts (macOS only)                                                                                                                                                                                                                        |
| `stop_streaming_session()`                                                                         | Drop the held capture, cascading to end decode/persist and release the shared context (macOS only)                                                                                                                                                                                                                                               | WP-68                 |
| `get_live_capture_snapshot()`                                                                      | Read the backend-owned live-capture phase, source, session, clock start, generation, revision, and error for renderer hydration                                                                                                                                                                                                                  | WP-112                |
| `generate_streaming_mfu(id)`                                                                       | Generate structured MFU for a Meeting transcript and persist it (Craft MFU)                                                                                                                                                                                                                                                                      | WP-77                 |
| `generate_streaming_prettify(id)`                                                                  | Generate a cleaned-transcript candidate for review; not persisted until accepted                                                                                                                                                                                                                                                                 | WP-75                 |
| `accept_streaming_prettify(id, text)`                                                              | Persist an accepted prettify candidate                                                                                                                                                                                                                                                                                                           | WP-75                 |
| `revert_streaming_prettify(id)`                                                                    | Delete the accepted prettification, restoring the raw per-window transcript                                                                                                                                                                                                                                                                      | WP-75                 |
| `translate_streaming_window(session_id, window_index, target_language, text, context?)`            | Translate one Meeting window into `"en"`/`"ru"` via the active summary LLM and persist it, keyed by `(session_id, window_index, target_language)`; called by the Live Translation queue (WP-93/WP-103). Optional `context` is the up-to-2 immediately preceding windows' own translations, concatenated, passed as reference-only prompt context | WP-92, WP-100, WP-103 |
| `list_streaming_translations(session_id, target_language)`                                         | Read every persisted translation for a session and target language, so the Live Translation queue (WP-93) reuses stored results instead of re-running the model                                                                                                                                                                                  | WP-93                 |
| `get_microphone_permission_status()` / `request_microphone_permission()`                           | Read TCC state without prompting, or explicitly request microphone access                                                                                                                                                                                                                                                                        | WP-109                |
| `show_recorder_workspace()`                                                                        | Show, unminimize and focus the main window, then emit `open_recorder_workspace` so the renderer routes to Recorder                                                                                                                                                                                                                               | WP-109                |
| `list_recorder_sessions()` / `open_recorder_session(id)`                                           | Read Recorder history summaries or a complete session with persisted ASR provenance and segments                                                                                                                                                                                                                                                 | WP-109                |
| `create_recorder_draft()`                                                                          | Persist and return an audio-free Recorder draft immediately so it can be selected, renamed, or deleted before capture                                                                                                                                                                                                                            | WP-109                |
| `rename_recorder_session(id, title)` / `delete_recorder_session(id)`                               | Manage inactive Recorder history and its app-owned audio                                                                                                                                                                                                                                                                                         | WP-109                |
| `clear_recorder_recording(id)`                                                                     | Delete inactive Recorder audio, raw segments, and polish while retaining the named row as an empty draft; fail without clearing text when audio cleanup fails                                                                                                                                                                                    | WP-109                |
| `start_recorder_session(draft_id?)` / `stop_recorder_session()`                                    | Run preflight, activate the selected draft in place (or create a shortcut-started session), begin default-microphone capture, or enter durable finalization                                                                                                                                                                                      | WP-109                |
| `recover_recorder_session(id)` / `export_recorder_wav(id)`                                         | Reconcile recoverable local audio or export the finalized native-rate CAF as WAV                                                                                                                                                                                                                                                                 | WP-109                |
| `update_recorder_segment(session_id, segment_id, text)`                                            | Persist an edit without rewriting raw audio or ASR provenance                                                                                                                                                                                                                                                                                    | WP-109                |
| `set_recorder_shortcut(value)` / `get_recorder_shortcut_status()`                                  | Atomically replace the global toggle chord or report its registration state                                                                                                                                                                                                                                                                      | WP-109                |
| `generate_recorder_polish(id)` / `accept_recorder_polish(id, text)` / `revert_recorder_polish(id)` | Generate, accept, or discard a derived local-LLM presentation while preserving raw segments and audio                                                                                                                                                                                                                                            | WP-109                |

Events: `transcription_progress { id, percent }` reports Whisper's 0–100
Transcription decode estimate. `transcription_phase { id, phase: "diarizing" }` marks the transition
between the Transcription run's two passes; completion and errors return through the
`transcribe_meeting` invoke promise. `model_download_progress { id, fraction,
stage }` uses `stage` =
`downloading` while bytes arrive and `verifying` while the fetched file is
SHA-hashed, a pass long enough on a large model that the UI must name it rather
than show a full bar. `models_changed { id, error }` announces the end of a
download to every screen, because Settings, which started it, may be closed by
then. The first downloaded language model selects itself. `Segment` is
the shared transcript unit
(`{ id, start_ms, end_ms, text, speaker_id? }`). Errors are `AppError` serialized
to a human-readable string.

**Meeting events:** `streaming_window { session_id, window_index, start_ms,
end_ms, text, language, outcome_ok }` fires once per decoded window, whether
it succeeded or fail-open-skipped (`outcome_ok` distinguishes the two, same
convention as the persisted row). `streaming_sources { session_id, mic,
system_audio }` fires once, right after a session starts. The compatibility
payload is always `mic: false, system_audio: true` for supported Meeting
capture. `streaming_session_ended { session_id }` fires once the decode
loop has fully ended and the final status is saved, after
`stop_streaming_session` and after a failure.

**Recorder events:** `recorder_partial { session_id, revision, text }` replaces
the one provisional phrase; `recorder_segment_committed` and
`recorder_session_changed` hydrate durable transcript/session updates;
`recorder_error { session_id?, message }` reports actionable capture, decode,
or finalization failure. Recorder also emits the shared `live_capture_state`.
