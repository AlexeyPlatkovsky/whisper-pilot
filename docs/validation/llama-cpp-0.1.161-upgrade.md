# llama.cpp 0.1.161 upgrade qualification

Date: 2026-12-23. Apple M5 Pro, 48 GiB, macOS 27.2.1, Xcode 27.3. All inference ran on Metal
against the models already downloaded by the app.

## Why

With `llama-cpp-2` 0.1.152, `mtmd` was linked statically and its 149 ggml calls resolved to
whisper.cpp's ggml 0.9.5 although it was compiled for 0.13.1. In 0.1.161 `mtmd` is a dylib bound to
llama.cpp's own ggml.

## Qwen3-ASR 1.7B

64 clips: 38 synthesized phrases and 26 twenty-second windows of a private recording.

| | 0.1.152, app linking | 0.1.161 |
| --- | ---: | ---: |
| Audio encode and prefill, median | 80 ms | 58 ms |
| Whole clip, median | 370 ms | 360 ms |

62 transcripts are identical. In the one differing synthesized phrase 0.1.161 is correct where
the previous build misheard a word; the other difference was not adjudicated.

## Qwen3.5 4B text model

- The pinned translation, polish and MFU smoke test and the cached-model latency test passed.
- The opt-in prompt comparison (`qwen_fast_compares`) **fails** with its fixed seed on 0.1.161:
  5 of 6 preservation controls. 0.1.152 passes it with 6 of 6.

Sampling runs at temperature 0.2, so the same 30 cases were repeated with six seeds per version:

| Mean over six seeds | 0.1.152 | 0.1.161 |
| --- | ---: | ---: |
| Exact, of 30 | 14.7 | 14.7 |
| Positive, of 24 | 9.0 | 9.2 |
| Preservation controls, of 6 | 5.67 | 5.50 |
| Critical errors | 4.3 | 3.8 |

The versions are not distinguishable. Both translate English words of mixed Russian/English
phrases into Russian in some cases; that is an existing limit of the cleanup prompt.

## Packaging

A release `.app` was built and launched in an empty profile. It loaded all llama, mtmd and ggml
libraries from its own `Contents/Frameworks`; their minimum macOS is 13.0. The build needed
`CARGO_PROFILE_RELEASE_STRIP=false`: with this Xcode the stripped proc-macro libraries do not load.
The DMG was not built.

## Not exercised

Live microphone and system-audio capture, and MFU generation through the UI.
