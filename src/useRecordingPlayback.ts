import { useRef, useState } from "react";
import type { RecorderSession } from "./ipc";

/** The saved audio of `active` beside its text. */
export function useRecordingPlayback(active: RecorderSession | null) {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const [playingId, setPlayingId] = useState<number | null>(null);

  function playFrom(sample: number) {
    const { current: audio } = audioRef;
    if (!active || !audio) return;
    audio.currentTime = sample / active.sample_rate;
    // It is also rejected when the user pauses before the audio has loaded.
    audio.play().catch(() => {});
  }

  /** Follows the player, several times a second. */
  function onPlayed() {
    const { current: audio } = audioRef;
    if (!active || !audio) return;
    const sample = audio.currentTime * active.sample_rate;
    const segment = active.segments.find(
      ({ start_sample, end_sample }) =>
        !audio.paused && sample >= start_sample && sample < end_sample,
    );
    setPlayingId(segment?.id ?? null);
  }

  return { audioRef, playingId, playFrom, onPlayed };
}
