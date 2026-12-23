# ADR-023: macOS decodes media files, ffmpeg is a fallback

- **Status:** accepted
- **Date:** 2026-12-23
- **Deciders:** Alexey Platkovsky
- **Supersedes:** ADR-004

## Context

ADR-004 sent every file through ffmpeg, so a new user could not transcribe anything before
installing it. macOS itself decodes all the formats people usually have.

## Decision

`audio::load_samples` reads a file through AVFoundation. Only when that fails does it run ffmpeg,
and only when ffmpeg is missing too does the user see an error that asks for it.

- Exact durations are requested. Otherwise AVFoundation guesses the length of AAC, Opus and
  variable-bitrate MP3 files and silently stops at the guess.
- References to other media, local or remote, are forbidden, which keeps ADR-021 true for a crafted
  QuickTime file.
- Channels are averaged in our code, because AVFoundation's own mix to mono is 3 dB louder.

## Consequences

- ffmpeg is optional on macOS. The Linux CI build still uses it.
- On 14 real files (MP4, MOV, MKV, WebM, M4A, AAC, MP3, WAV, FLAC, OGG, Opus) both decoders give
  the same length within 50 ms and the same level; AVFoundation is up to twice as fast.
- Older macOS versions may read fewer formats; those files then need ffmpeg. This was measured on
  macOS 27.2 only.

## Alternatives Considered

- **Bundle ffmpeg** — adds tens of megabytes and a licence to ship for formats macOS already reads.
- **symphonia** — a pure Rust decoder without Opus support and without most video containers.
