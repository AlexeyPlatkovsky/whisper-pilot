# speakrs qualification

Date: 2026-12-23. Apple M5 Pro, 48 GiB, macOS 27.2. All audio stayed on the machine. Three private
recordings were used; the WP-50 and WP-62 references no longer exist. The true speaker changes were
judged by reading a timed transcript next to the labels, not from an annotated reference, so no
error rate is given.

Compared: the pipeline shipped until then (pyannote segmentation 3.0, CAM++ embeddings, threshold clustering)
and `speakrs` 0.8.1 in its native CPU mode (pyannote segmentation 3.0, WeSpeaker embeddings, PLDA
and VBx clustering).

## Speakers found

Seconds of speech per speaker:

| Recording                      | Shipped, 0.80 | Shipped, 0.85 | speakrs |
| ------------------------------ | ------------- | ------------- | ------- |
| 8:40, dialogue                 | 145           | 145           | 104, 34 |
| 18:48, one voice               | 777, 0        | 777, 1        | 725, 0  |
| 21:05, presenter and questions | 640, 102, 13  | 717, 31       | 669, 51 |

- In the dialogue the shipped pipeline merges both people at either threshold; speakrs separates
  them, and its changes follow the questions and answers.
- In the third recording, 0.80 gives part of the presenter's speech to other speakers. 0.85 finds
  the right number but leaves the listener's questions with the presenter. speakrs separates them.

## Cost

|                | Shipped      | speakrs, CPU |
| -------------- | ------------ | ------------ |
| Time for 21:05 | 129 s        | 50 s         |
| Peak memory    | not measured | 0.55 GB      |
| Model files    | 2, 37 MB     | 9, 33 MB     |
| ONNX Runtime   | needed       | not needed   |

The shipped time comes from a debug build with three recordings running side by side; the speakrs
time from an optimized build running alone. The ratio is therefore an indication only.

speakrs is Apache-2.0 and needs Rust 1.96. Its models (`avencera/speakrs-models`) are CC-BY-4.0,
which requires attribution. Its CoreML mode needs 67 files and was not measured.

## In the app

The same three recordings through the worker process of the app give the same speakers. All three
joined into one file of 48:33 took 148 s with other work running beside it, peaked at 0.66 GB, and
gave five speakers, the sum of the three (2, 1 and 2). Whether somebody speaks in two of them was
not checked. Silence of 0 to 30 s gives no turns. The worker of a packaged app, started without any
environment, finds as many turns and speakers in one minute of the first recording as the build it
was compared with. An unoptimized build needs 38 s for a minute of audio, so development builds
optimize the engine (3 s).

## Not checked

More than two people in one conversation, speech over speech, and recordings longer than 49 minutes.
