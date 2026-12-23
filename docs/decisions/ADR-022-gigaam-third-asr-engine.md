# ADR-022: GigaAM v4 as an optional Russian/English ASR engine

- **Status:** accepted
- **Date:** 2026-12-22
- **Deciders:** Alexey Platkovsky
- **Relates to:** [ADR-019](ADR-019-capability-aware-asr-and-qwen3-recorder.md) and
  [ADR-021](ADR-021-local-only-runtime.md)

## Context

GigaAM v4 (SberDevices, MIT) is a 0.24B-parameter Russian/English transducer published for
`sherpa-onnx`, which the app then already linked for diarization. Its INT8 export is 247 MB against
874 MB for Whisper large-v3-turbo Q8.

## Decision

Offer it as a third, optional transcription model for all three modes. Whisper remains the default.

- It runs in-process on the CPU, leaving the GPU to the text LLM, through the official
  `sherpa-onnx` crate, which is linked statically together with its ONNX Runtime. The first binding,
  `sherpa-rs`, was archived.
- The catalog pins four files at revision `963201ca6ea635f0c37efa8b1d1ab62f9b47cdb1` of the
  `csukuangfj` Hugging Face export, each verified by SHA-256.
- The binding returns text only, so segment times are the bounds of decode windows. Files are cut
  into contiguous windows of at most 20 seconds at the quietest moment of their second half.
  Windows never overlap, in files or live: without timestamps an overlap would duplicate words,
  so the live pipeline's replay after a forced cut is switched off for this engine.
- The model reports no language. Each result is labelled `ru` or `en` by its dominant script.

## Consequences

- Only Russian and English are recognized. Other languages need Whisper or Qwen3-ASR.
- Speaker labels are assigned per window, coarser than with Whisper's segments.
- There is no context prompt and no separate fast partial decode.
- Measured results are in
  [`gigaam-v4-qualification.md`](../validation/gigaam-v4-qualification.md). On a real recording it
  did not beat Whisper on file transcription, so it is a choice and not a replacement.

## Alternatives Considered

- **Replace Whisper.** Rejected: the real-recording result was a tie, and GigaAM lacks timestamps
  and other languages.
- **One-pass decoding of a whole file.** Rejected: memory grows quadratically with length.
- **GGUF export through another runtime.** Rejected: it adds a dependency for a model the current
  runtime already loads.
- **GigaAM Multilingual v2.** Deferred: its `sherpa-onnx` export is not merged.
