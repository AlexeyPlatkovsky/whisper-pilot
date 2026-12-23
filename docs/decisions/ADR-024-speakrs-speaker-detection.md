# ADR-024: speakrs finds the speakers

- **Status:** accepted
- **Date:** 2026-12-23
- **Deciders:** Alexey Platkovsky
- **Supersedes:** ADR-005

## Context

The app ran the segmentation model through its own `ort` binding, took voice embeddings from the
archived `sherpa-rs` and clustered them with its own code and a hand-tuned threshold. On a real
dialogue this pipeline merged both people into one speaker at every usable threshold.

## Decision

Use `speakrs` 0.8.1 in its native CPU mode for the whole task: pyannote segmentation 3.0, WeSpeaker
embeddings, and PLDA with VBx clustering, which needs no threshold from us.

- One model of nine files replaces the choice between CAM++ and TitaNet-large. It is pinned to a
  revision and verified by SHA-256 like every other model. An earlier choice of either model counts
  as the choice of the new one, which the user has to download once.
- The engine stays in a child process (ADR-013). It reports no progress, so the worker tells the
  app that it is busy as long as its own CPU time grows.
- There is no second attempt with another model after a crash.
- The crate's `online` feature, its own downloader, stays off (ADR-021).

## Consequences

- Four direct dependencies (`ort`, `ndarray`, `tar`, `bzip2`) and three modules of our own are gone.
  The crate needs Rust 1.96.
- A dialogue and a talk with questions are now separated correctly; see the
  [measurements](../validation/speakrs-qualification.md).
- A process that computes forever is not noticed. One that waits forever is.
- The number of speakers cannot be given in advance (WP-49).
- The models are CC-BY-4.0 and credited in the README.
- Files of the earlier models, up to 140 MB, stay in the `models` directory until the user deletes
  them: `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx`, `nemo_en_titanet_large.onnx` and
  `sherpa-onnx-pyannote-segmentation-3-0*`.

## Alternatives Considered

- **Keep the pipeline and move it to the official `sherpa-onnx` crate** — the errors come from
  threshold clustering, which would stay.
- **speakrs with CoreML** — needs 67 files and was not measured.
