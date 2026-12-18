import { useCallback, type Dispatch, type SetStateAction } from "react";
import { stopStreamingSession } from "./ipc";

interface StreamingCaptureActionsProps {
  meetingTranscriptionActive: boolean;
  activeId: number | null;
  isRunning: boolean;
  startSession: (resumeId: number | null) => Promise<void>;
  setIsStartPending: Dispatch<SetStateAction<boolean>>;
  setIsStopPending: Dispatch<SetStateAction<boolean>>;
  setError: Dispatch<SetStateAction<string | null>>;
}

export function useStreamingCaptureActions({
  meetingTranscriptionActive,
  activeId,
  isRunning,
  startSession,
  setIsStartPending,
  setIsStopPending,
  setError,
}: StreamingCaptureActionsProps) {
  const handleStart = useCallback(async () => {
    if (meetingTranscriptionActive) return;
    const resumeId = activeId !== null && !isRunning ? activeId : null;
    setIsStartPending(true);
    try {
      await startSession(resumeId);
    } finally {
      setIsStartPending(false);
    }
  }, [
    activeId,
    isRunning,
    meetingTranscriptionActive,
    setIsStartPending,
    startSession,
  ]);

  const handleStop = useCallback(async () => {
    setError(null);
    setIsStopPending(true);
    try {
      await stopStreamingSession();
    } catch (error) {
      setError(String(error));
    } finally {
      setIsStopPending(false);
    }
  }, [setError, setIsStopPending]);

  return { handleStart, handleStop };
}
