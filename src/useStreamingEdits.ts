import { useCallback, useRef, type Dispatch, type RefObject } from "react";
import {
  updateStreamingMfu,
  updateStreamingWindow,
  type StreamingWindow,
} from "./ipc";
import type { MfuText } from "./MfuPanel";
import type {
  StreamingScreenAction,
  StreamingScreenState,
} from "./streamingScreen";

const MFU_SAVE_DELAY_MS = 500;

/** Saves the user's corrections of the open meeting, one after another. */
export function useStreamingEdits(
  stateRef: RefObject<StreamingScreenState>,
  dispatch: Dispatch<StreamingScreenAction>,
) {
  const savesRef = useRef<Promise<void>>(Promise.resolve());
  const pendingMfuRef = useRef<{
    timer: ReturnType<typeof setTimeout>;
    save: () => void;
  } | null>(null);

  const save = useCallback(
    (id: number, write: () => Promise<void>, undo?: () => void) => {
      savesRef.current = savesRef.current.then(write).catch((reason) => {
        undo?.();
        dispatch({ type: "error", error: String(reason), id });
      });
    },
    [dispatch],
  );

  /** For work that reads the meeting from the store or replaces it. */
  const flushEdits = useCallback(() => {
    const pending = pendingMfuRef.current;
    if (pending) {
      clearTimeout(pending.timer);
      pending.save();
    }
    return savesRef.current;
  }, []);

  /** The meeting is named, because a phrase is also saved while the screen
   * already changes to another one. */
  const editWindow = useCallback(
    (id: number, edited: StreamingWindow, text: string) => {
      if (edited.text === text) return;
      const index = edited.window_index;
      const show = (shown: string) =>
        dispatch({ type: "windowEdited", id, index, text: shown });
      show(text);
      save(
        id,
        () => updateStreamingWindow(id, index, text),
        () => show(edited.text),
      );
    },
    [dispatch, save],
  );

  const editMfu = useCallback(
    (field: keyof MfuText, value: string) => {
      const { id, mfu } = stateRef.current;
      if (id === null || !mfu) return;
      const edited = { ...mfu, [field]: value };
      dispatch({ type: "mfuEdited", id, mfu: edited });
      if (pendingMfuRef.current) clearTimeout(pendingMfuRef.current.timer);
      const saveNow = () => {
        pendingMfuRef.current = null;
        save(id, () => updateStreamingMfu(id, edited));
      };
      pendingMfuRef.current = {
        save: saveNow,
        timer: setTimeout(saveNow, MFU_SAVE_DELAY_MS),
      };
    },
    [dispatch, save, stateRef],
  );

  return { editWindow, editMfu, flushEdits };
}
