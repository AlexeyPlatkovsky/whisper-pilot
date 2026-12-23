# Repetition and translation guards

Date: 2026-12-23. Apple M5 Pro, macOS 27.2.1, llama.cpp 0.1.161, real Metal.

## Qwen3-ASR repetition loop

One 20-second window of a private recording looped under greedy decoding. Through the app's decode
it produced 1027 words in 20 s before the fix and 18 words in 1.3 to 2.1 s after it. The check is
`real_qwen_looping_window_is_contained_when_fixture_paths_are_available`
(`QWEN3_ASR_GGUF_LOOP_AUDIO`). A loop without spaces between the repeats is not detected.

## Cleanup translating English words

Measured by applying the guard to saved Qwen3.5 4B outputs for the 30-case corpus, six sampler
seeds on llama.cpp 0.1.161.

| Mean per run | Model alone | With the guard |
| --- | ---: | ---: |
| Exact, of 30 | 14.7 | 15.8 |
| Preservation controls, of 6 | 5.50 | 6.00 |

Every real translation in these outputs was restored. Not caught: a translated word that moved
elsewhere in the sentence, one that also occurs untranslated in the same text, or one on the filler
list. The opt-in gate `qwen_fast_compares` scores the model alone and was not changed.

## Qwen3-ASR translating mixed speech: no prompt fixes it

Qwen3-ASR 1.7B on 337 code-switched clips (`byan/cs-fleurs`) and 100 clips each of Russian and
English FLEURS, decoded with different system prompts. Nothing in the app was changed.

| System prompt | Mixed WER | English words kept | Answered in English | Russian WER | English WER |
| --- | ---: | ---: | ---: | ---: | ---: |
| None (the app's first window) | 33.8% | 57% | 72 | 3.1% | 4.6% |
| English instruction not to translate | 35.8% | 63% | 91 | 3.3% | 4.8% |
| English note about mixed speech | 33.1% | 63% | 73 | 3.1% | 5.1% |
| Mixed example sentence | 32.2% | 57% | 66 | 3.1% | 4.5% |
| Russian instruction | 33.4% | 58% | 62 | 3.2% | 5.0% |
| Output forced to start as Russian | 34.8% | 28% | 4 | 3.1% | 55.9% |

The app also passes the previous transcript as context from the second window on; that was not
measured here. For mixed Russian/English speech GigaAM (10.4% on the same clips) is the better
choice.
