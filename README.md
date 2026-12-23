# WhisperPilot

![Version](https://img.shields.io/badge/version-1.37.9-6f55ff?style=flat-square)
![macOS](https://img.shields.io/badge/platform-macOS%2013%2B-111827?style=flat-square&logo=apple)
![Local-first](https://img.shields.io/badge/privacy-local--first-0f766e?style=flat-square)
![License](https://img.shields.io/badge/license-Apache--2.0-2563eb?style=flat-square)

WhisperPilot is a macOS app for local transcription. It turns files, live
system audio, and microphone recordings into editable transcripts while keeping
the core transcription and AI workflows on your Mac.

See the [version roadmap](ROADMAP.md) for the planned `v1.40` and `v1.50`
milestones.

## Three ways to work

### Transcription

Drop an audio or video file on the window, transcribe it locally, and edit the
result in place. The app can tell the speakers apart, and it uses the names you
give them in the structured notes (MFU): summary, decisions, action items, open
questions, and participants.

![Transcription workspace](images/transcription.jpg)

### Meeting

Listen to system audio during a live meeting, follow the transcript as it
arrives, and optionally show a paired translation into English or Russian.
Completed sessions remain in the local library for later editing, notes, and
export. The audio of a meeting is not kept.

![Meeting workspace with translation](images/meeting%20with%20transpation.jpg)

### Recorder

Capture your microphone into durable local audio, continue a recording later,
review the transcript as it settles, and polish it in place. Click the time of a
paragraph to play the recording from there. Export either text or WAV audio. A
global shortcut (Control + Option + Space by default) starts and stops a
recording from any app.

![Recorder workspace](images/records.jpg)

### In every mode

- **Search:** the library search looks in titles and in the text of the items.
  Find in Transcript (⌘F) highlights every match in the open one.
- **Export:** plain text, Markdown, or subtitles (SRT and WebVTT). The type is set
  once in Settings.
- **Shortcuts:** New (⌘N), Open Audio or Video (⌘O), and Settings (⌘,) are in the
  menu bar.

## Local models and settings

Choose the local models that fit your hardware and download them in Settings:

- **Transcription:** Whisper large-v3-turbo is the default. GigaAM v4 is
  recommended for Russian and English. Qwen3-ASR 1.7B is also supported. One
  choice applies to all three modes.
- **Speakers:** one small model (31 MB) tells the speakers of a file apart.
- **Notes, translation, and polishing:** Qwen3.5 4B is recommended. Two larger
  models are slower but aim at better text.

Appearance and status colors are configured in Settings too.

![Model settings](images/settings%20models.jpg)

![Appearance settings](images/settings%20colors.jpg)

## Requirements

- Apple Silicon Mac running macOS 13 or later
- Optional: [`ffmpeg`](https://ffmpeg.org/) (`brew install ffmpeg`) for media files macOS cannot read

## Run from source

WhisperPilot is not distributed as a packaged download yet.

```sh
npm install
npm run tauri:dev
```

The first run compiles the Metal-accelerated local Whisper engine. See the
[developer guide](docs/development.md) for setup, validation, and packaging.

## Build

```sh
npx tauri build
```

The DMG is written under `src-tauri/target/release/bundle/dmg/`.

## Privacy

Your transcripts, Recorder audio, model files, and local AI work stay on your
Mac. See the [privacy boundary](docs/architecture/desktop.md#security-and-privacy)
for the complete technical description.

## License

[Apache License 2.0](LICENSE)

Speaker detection downloads
[speakrs-models](https://huggingface.co/avencera/speakrs-models) by Avencera, licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). They are conversions of the pyannote and
WeSpeaker models.
