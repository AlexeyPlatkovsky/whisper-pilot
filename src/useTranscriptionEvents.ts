import {
  useEffect,
  useRef,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from "react";
import {
  onTranscriptionPhase,
  onTranscriptionProgress,
  openMeeting,
  type Meeting,
} from "./ipc";
import { useIpcListeners } from "./useIpcListeners";

/** Follows the phases and the progress of the transcription that is running. */
export function useTranscriptionEvents({
  transcribingId,
  activeMeetingIdRef,
  applyActiveMeeting,
  upsertSummary,
  setTranscribingPhase,
  setTranscribingProgress,
}: {
  transcribingId: number | null;
  activeMeetingIdRef: RefObject<number | null>;
  applyActiveMeeting: (meeting: Meeting) => void;
  upsertSummary: (meeting: Meeting) => void;
  setTranscribingPhase: Dispatch<SetStateAction<"transcribing" | "diarizing">>;
  setTranscribingProgress: Dispatch<SetStateAction<number | null>>;
}) {
  const transcribingIdRef = useRef(transcribingId);
  useEffect(() => {
    transcribingIdRef.current = transcribingId;
  }, [transcribingId]);

  /** The text is stored before the speakers are looked for, so it can be read
   * already. Nobody is taken away from another item for that. */
  async function showText(id: number) {
    if (activeMeetingIdRef.current !== id) return;
    try {
      const meeting = await openMeeting(id);
      if (activeMeetingIdRef.current !== id) return;
      applyActiveMeeting(meeting);
      upsertSummary(meeting);
    } catch {
      // The end of the run brings the text as well.
    }
  }

  useIpcListeners(() => [
    () =>
      onTranscriptionPhase(({ id, phase }) => {
        if (id !== transcribingIdRef.current) return;
        setTranscribingPhase(phase);
        setTranscribingProgress(null);
        if (phase === "diarizing") void showText(id);
      }),
    () =>
      onTranscriptionProgress(({ id, percent }) => {
        if (id !== transcribingIdRef.current) return;
        setTranscribingProgress(Math.max(0, Math.min(100, percent)));
      }),
  ]);
}
