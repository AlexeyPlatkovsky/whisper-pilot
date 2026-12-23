import { useCallback, useRef, useState } from "react";
import { updateRecorderSegment, type RecorderSegment } from "./ipc";

/** The corrections of the open recording that are typed but not stored yet, by
 * segment id. They are saved one after another. */
export function useRecorderEdits({
  onSaved,
  onError,
}: {
  onSaved: (sessionId: number, segment: RecorderSegment) => void;
  onError: (sessionId: number, reason: unknown) => void;
}) {
  const [edits, setEdits] = useState<Record<number, string>>({});
  const saves = useRef<Promise<void>>(Promise.resolve());

  const edit = (segmentId: number, text: string) =>
    setEdits((current) => ({ ...current, [segmentId]: text }));

  function saveEdit(sessionId: number, segmentId: number, text: string) {
    saves.current = saves.current.then(async () => {
      try {
        const stored = await updateRecorderSegment(sessionId, segmentId, text);
        onSaved(sessionId, stored);
      } catch (reason) {
        onError(sessionId, reason);
      }
      // The stored text shows again, unless the user has typed on.
      setEdits(({ [segmentId]: typed, ...others }) =>
        typed === undefined || typed === text
          ? others
          : { ...others, [segmentId]: typed },
      );
    });
  }

  const discardEdits = useCallback(() => setEdits({}), []);
  const flushEdits = () => saves.current;
  return { edits, edit, saveEdit, discardEdits, flushEdits };
}
