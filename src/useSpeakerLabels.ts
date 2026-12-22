import { useCallback, useState } from "react";
import type { Meeting } from "./ipc";

type Labels = Record<number, string>;
type Entry = { speakers: string; labels: Labels };

const NO_LABELS: Labels = {};

/** Which speakers a transcript has, in order of turns. Text edits, title
 * renames and reopening keep it; a different source or diarization does not. */
function speakersOf(meeting: Meeting): string {
  const turns = meeting.segments
    .map((segment) => segment.speaker_id)
    .filter((id, index, all) => index === 0 || id !== all[index - 1]);
  return JSON.stringify([meeting.source_path ?? null, turns]);
}

/** Session-only speaker names, kept per meeting. */
export function useSpeakerLabels(meeting: Meeting | null) {
  const [entries, setEntries] = useState<Record<number, Entry>>({});
  const id = meeting?.id ?? null;
  const speakers = meeting ? speakersOf(meeting) : "";
  const entry = id === null ? undefined : entries[id];
  const speakerLabels = entry?.speakers === speakers ? entry.labels : NO_LABELS;

  const renameSpeaker = useCallback(
    (speakerId: number, label: string) => {
      if (id === null) return;
      setEntries((current) => {
        const kept = current[id];
        const labels = kept?.speakers === speakers ? kept.labels : NO_LABELS;
        return {
          ...current,
          [id]: { speakers, labels: { ...labels, [speakerId]: label } },
        };
      });
    },
    [id, speakers],
  );

  /** For a removed or replaced source and for Clear. */
  const forgetSpeakerLabels = useCallback((meetingId: number) => {
    setEntries((current) => {
      const next = { ...current };
      delete next[meetingId];
      return next;
    });
  }, []);

  return { speakerLabels, renameSpeaker, forgetSpeakerLabels };
}
