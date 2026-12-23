import { useState, type RefObject } from "react";
import { openFileDialog, setMeetingSource, type Meeting } from "./ipc";

/** Attaching files to transcriptions. Transcribing them is a separate step. */
export function useMeetingSource({
  active,
  activeMeetingIdRef,
  hasContent,
  applyActiveMeeting,
  upsertSummary,
  flushMeetingWrites,
  createEmpty,
  onError,
}: {
  active: Meeting | null;
  activeMeetingIdRef: RefObject<number | null>;
  /** The open transcription has a transcript or an MFU to lose. */
  hasContent: boolean;
  applyActiveMeeting: (meeting: Meeting) => void;
  upsertSummary: (meeting: Meeting) => void;
  flushMeetingWrites: (id: number) => Promise<void>;
  createEmpty: () => Promise<Meeting | null>;
  onError: (message: string) => void;
}) {
  const [replacement, setReplacement] = useState<{
    id: number;
    path: string;
  } | null>(null);

  // Detaching (`null`) keeps the transcript; another file starts from scratch.
  async function changeSource(id: number, path: string | null) {
    try {
      // The result replaces the editor, so a debounced edit must land first.
      await flushMeetingWrites(id);
      const meeting = await setMeetingSource(id, path);
      if (activeMeetingIdRef.current === id) applyActiveMeeting(meeting);
      upsertSummary(meeting);
    } catch (reason) {
      onError(String(reason));
    }
  }

  async function chooseFile() {
    if (!active) return;
    try {
      const path = await openFileDialog();
      if (!path) return;
      if (hasContent) setReplacement({ id: active.id, path });
      else await changeSource(active.id, path);
    } catch (reason) {
      onError(String(reason));
    }
  }

  /** The first file goes to the open transcription while that is empty. Every
   * other file gets a new one, so nothing is ever replaced. */
  async function addFiles(paths: string[]) {
    const isEmpty = active !== null && !active.source_path && !hasContent;
    for (const [index, path] of paths.entries()) {
      const target = index === 0 && isEmpty ? active : await createEmpty();
      if (!target) return;
      await changeSource(target.id, path);
    }
  }

  return {
    replacement,
    cancelReplacement: () => setReplacement(null),
    confirmReplacement: () => {
      if (replacement) void changeSource(replacement.id, replacement.path);
      setReplacement(null);
    },
    chooseFile,
    removeFile: () => active && void changeSource(active.id, null),
    addFiles,
  };
}
