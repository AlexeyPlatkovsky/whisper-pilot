# Live speech detection

Date: 2026-12-23. Apple M5 Pro, 48 GiB, macOS 27.2. All audio stayed on the machine.

The live decode loop of Meeting and Recorder splits audio into utterances. Until this date it
compared loudness with fixed and relative thresholds; now it uses the Silero VAD model v6.2.0.

## Method

One private 8:40 Russian conversation with English technical terms and long silences, the same
recording and reference as in the [GigaAM qualification](gigaam-v4-qualification.md). The file was
fed to the live loop in 100 ms chunks. Word error rate; lower-cased, punctuation dropped. The
reference was checked by ear only in part, so the figures compare the methods.

## Result

| Splitting            | Whisper | GigaAM | Audio sent to the model |
| -------------------- | ------: | -----: | ----------------------: |
| Loudness thresholds  |   60.8% |  30.5% |                   517 s |
| Silero, shipped loop |   28.9% |  23.2% |                   241 s |

Most of the difference is text that Whisper invents for silence: it wrote 583 words where 436 were
spoken, and 446 after the change. For comparison, whole-file Transcription of this recording gives
21.1% with Whisper and 22.2% with GigaAM.

A longer minimum utterance (6 or 10 s) improved GigaAM by at most 2.5 points and Whisper not at
all, so the minimum stays at two seconds and text is confirmed sooner.

Scoring 519 seconds of audio takes 0.8 s of one CPU core.

## Not checked

Qwen3-ASR, other recordings with a reference, and a live microphone or system-audio session.

## Model

`ggml-silero-v6.2.0.bin` from `ggml-org/whisper-vad`, 885,098 bytes, SHA-256
`2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987`. MIT licence, kept next to the
file in `src-tauri/assets/silero-vad/`.
