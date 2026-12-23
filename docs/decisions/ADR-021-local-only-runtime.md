# ADR-021: Local-only runtime

- **Status:** accepted
- **Date:** 2026-12-18
- **Deciders:** Alexey Platkovsky
- **Relates to:** [ADR-011](ADR-011-settings-and-model-management.md),
  [ADR-014](ADR-014-streaming-mode-coexists-with-batch-meeting.md), and
  [ADR-015](ADR-015-live-translation-shared-llm-concurrent-single-flight.md)

## Context

WP-104 and WP-106 added optional Cloud Meeting transcription through Deepgram,
AssemblyAI, and OpenAI with user-supplied API keys. It put a credential store,
an authenticated WebSocket client, and an audio-upload path into a tool that is
used locally. The actively exploited Vite dev-server vulnerability
CVE-2026-140097 also showed that a dev server bindable to the LAN is an
unnecessary exposure for a desktop-only app.

## Decision

The app is local-only. The single permitted network operation is the
user-initiated download of a model from the fixed catalog.

- Cloud Meeting, its provider settings, its Keychain access, and the provisional
  translation preview that only Cloud partials used are removed.
- `models/download.rs` is the only module that may use a network client.
- The packaged webview CSP allows connections to Tauri IPC only. Desktop
  `tauri dev` loads Vite directly, so the CSP must be checked in a package.
- ffmpeg opens only the `file` and `pipe` protocols, so a crafted media file
  cannot make it fetch a remote resource. AVFoundation, which reads files first
  (ADR-023), may not follow references to other media.
- The Vite dev server binds to `localhost`; `TAURI_DEV_HOST` is not supported.
- There is no in-app updater.

## Consequences

- Meetings recorded with a Cloud engine stay readable and resume locally. Their
  legacy `streaming_session_configuration` rows are left in place, unread.
- A `cloud_provider` value in an older `settings.json` is ignored and dropped on
  the next settings write.
- API keys saved by earlier versions stay in macOS Keychain under
  `com.whisperpilot.cloud-api-keys` until the user deletes them.
- `cargo build` still downloads crates and the sherpa-onnx libraries; that is a
  build-time step, not app behavior.

- The bundled `libllama-common` dylib contains llama.cpp's own download code. The
  app never calls it; the contract test covers app sources, not that binary.

## Alternatives considered

- **Keep Cloud Meeting disabled by default.** Rejected: the credential and
  upload code would still ship and need maintenance.
- **Put it behind a Cargo feature.** Rejected: no current use justifies a second
  build variant.
