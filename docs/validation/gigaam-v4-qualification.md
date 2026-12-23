# GigaAM v4 qualification

Date: 2026-12-22. Apple M5 Pro, 48 GiB, macOS 27.2.1. All audio stayed on the machine. Model files
are the four pinned in the catalog. GigaAM decodes on the CPU (4 threads); Whisper is
large-v3-turbo Q8 on Metal.

## Synthesized speech

38 short phrases read by macOS voices, clean and again with echo and noise at 10 dB SNR. One
Russian voice. Word error rate, excluding number-formatting cases:

| Condition | Whisper | GigaAM |
| --- | ---: | ---: |
| Clean | 7.6% | 2.0% |
| Noisy | 12.1% | 8.6% |

Most of the gap came from alternating-language phrases, where Whisper dropped or translated a
sentence in 6 of 12 runs and GigaAM lost one in 2. These runs used a standalone harness with
Whisper's quality decode settings.

## Real recording

One private 8m40s Russian conversation with English technical terms. The reference was produced by
a cloud transcription service and checked by ear only at five disputed places, so the figures
compare models rather than state absolute accuracy.

| Path | WER | CER |
| --- | ---: | ---: |
| Whisper, app Transcription | 21.1% | 13.0% |
| GigaAM, app Transcription | 22.2% | 15.5% |
| GigaAM, live pipeline fed from the file | 30.3% | 20.5% |

The live pipeline figure has no Whisper counterpart through the same path.

## App verification

In a debug build with isolated application data: the four files downloaded from Settings and passed
verification, the model was selected, and the recording was transcribed into 35 timestamped windows
labelled `ru`. Diarization then finished; it found one speaker with GigaAM and with Whisper alike.

Live microphone and system-audio capture were **not** exercised with GigaAM. The live decode
pipeline was exercised by an opt-in test.

## Reproducing

```bash
GIGAAM_MODEL_DIR=/path/to/gigaam-v4 GIGAAM_TEST_AUDIO=/path/to/speech.wav \
  cargo test --manifest-path src-tauri/Cargo.toml --lib real_gigaam -- --nocapture
```

Set `GIGAAM_LIVE_TRANSCRIPT_OUT` to also write the live pipeline's committed text for scoring.

## Public test sets, all three engines

Date: 2026-12-23, same machine; Qwen3-ASR 1.7B Q8_0 on llama.cpp 0.1.161. Clips were decoded one
at a time by a standalone harness. Word error rate; lower-cased, punctuation dropped, numbers not
unified.

| Set | Clips | Whisper | Qwen3-ASR | GigaAM |
| --- | ---: | ---: | ---: | ---: |
| Mixed Russian/English (`byan/cs-fleurs`, read speech) | 337 | 15.7% | 33.8% | 10.4% |
| — English words kept in Latin script | | 73% | 57% | 85% |
| — answered almost entirely in English | | 8 | 72 | 2 |
| Russian (`google/fleurs`) | 775 | 4.6% | 5.0% | 3.6% |
| English (`google/fleurs`) | 647 | 5.0% | 4.1% | 5.9% |
| English meetings (AMI IHM, first test shard, ≥2 s) | 1091 | 21.7% | 15.0% | 12.6% |

Real-time factor on 150 of these clips (mean 9 s): Whisper 8x, Qwen 21x, GigaAM 29x. Whisper pads
every clip to 30 seconds, which understates its speed on long files.

On the private recording cut into 20-second windows Qwen looped on one of 26 windows, repeating one
word about 240 times. 0.1.152 produced the same output. The app now contains such a run
([`asr-cleanup-guards.md`](asr-cleanup-guards.md)).

Neither GigaAM's training data nor the others' is published, so contamination of these public sets
cannot be ruled out. `cs-fleurs` is licensed for non-commercial use and is not stored here.
