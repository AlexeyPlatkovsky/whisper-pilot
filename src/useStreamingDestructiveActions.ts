import {
  useCallback,
  type Dispatch,
  type MutableRefObject,
  type SetStateAction,
} from "react";
import {
  clearStreamingSession,
  deleteStreamingSession,
  type StreamingMfu,
  type StreamingWindow,
} from "./ipc";
import { type TranslationEntry } from "./streamingText";

type PartialTranscript = { text: string } | null;
type TranslationQueueItem = {
  sessionId: number;
  targetLanguage: "ru" | "en";
  token: number;
  windowIndex: number;
  sourceText: string;
};

/** Owns destructive meeting cleanup and deliberately rejects failures so the
 * shared confirmation can re-enable a visible retry affordance. */
export function useStreamingDestructiveActions({
  activeId,
  activeIdRef,
  deleteTarget,
  refreshSessions,
  setError,
  setActiveId,
  setWindows,
  setMfu,
  setCraftFailedId,
  setPrettifiedText,
  setPrettifyFailedId,
  setPendingPrettify,
  setTranslationEnabled,
  commitTranslations,
  translationQueueRef,
  translationTokenRef,
  persistedTranslationsRef,
  setPersistedReady,
  setDeleteTarget,
  setPartialTranscript,
  setClearPending,
}: {
  activeId: number | null;
  activeIdRef: MutableRefObject<number | null>;
  deleteTarget: { id: number; title: string } | null;
  refreshSessions: () => Promise<void>;
  setError: Dispatch<SetStateAction<string | null>>;
  setActiveId: Dispatch<SetStateAction<number | null>>;
  setWindows: Dispatch<SetStateAction<StreamingWindow[]>>;
  setMfu: Dispatch<SetStateAction<StreamingMfu | null>>;
  setCraftFailedId: Dispatch<SetStateAction<number | null>>;
  setPrettifiedText: Dispatch<SetStateAction<string | null>>;
  setPrettifyFailedId: Dispatch<SetStateAction<number | null>>;
  setPendingPrettify: Dispatch<
    SetStateAction<{ original: string; cleaned: string } | null>
  >;
  setTranslationEnabled: Dispatch<SetStateAction<boolean>>;
  commitTranslations: (next: Map<number, TranslationEntry>) => void;
  translationQueueRef: MutableRefObject<TranslationQueueItem[]>;
  translationTokenRef: MutableRefObject<number>;
  persistedTranslationsRef: MutableRefObject<
    Map<number, { text: string; sourceText: string }>
  >;
  setPersistedReady: Dispatch<SetStateAction<boolean>>;
  setDeleteTarget: Dispatch<
    SetStateAction<{ id: number; title: string } | null>
  >;
  setPartialTranscript: Dispatch<SetStateAction<PartialTranscript>>;
  setClearPending: Dispatch<SetStateAction<boolean>>;
}) {
  const confirmDelete = useCallback(async () => {
    if (!deleteTarget) return;
    const target = deleteTarget;
    setError(null);
    try {
      await deleteStreamingSession(target.id);
      setActiveId((current) => {
        if (current !== target.id) return current;
        setWindows([]);
        setMfu(null);
        setCraftFailedId((failedId) =>
          failedId === target.id ? null : failedId,
        );
        setPrettifiedText(null);
        setPrettifyFailedId((failedId) =>
          failedId === target.id ? null : failedId,
        );
        setPendingPrettify(null);
        setTranslationEnabled(false);
        commitTranslations(new Map());
        translationQueueRef.current = [];
        translationTokenRef.current += 1;
        persistedTranslationsRef.current = new Map();
        setPersistedReady(false);
        return null;
      });
      await refreshSessions();
      setDeleteTarget(null);
    } catch (error) {
      setError(String(error));
      throw error;
    }
  }, [
    activeId,
    commitTranslations,
    deleteTarget,
    persistedTranslationsRef,
    refreshSessions,
    setActiveId,
    setCraftFailedId,
    setDeleteTarget,
    setError,
    setMfu,
    setPendingPrettify,
    setPersistedReady,
    setPrettifiedText,
    setPrettifyFailedId,
    setTranslationEnabled,
    setWindows,
    translationQueueRef,
    translationTokenRef,
  ]);

  const confirmClear = useCallback(async () => {
    const id = activeIdRef.current;
    if (id === null) return;
    setError(null);
    try {
      const session = await clearStreamingSession(id);
      if (activeIdRef.current !== id) return;
      setWindows(session.windows);
      setMfu(session.mfu ?? null);
      setPrettifiedText(session.prettified_text ?? null);
      setPendingPrettify(null);
      setCraftFailedId((failedId) => (failedId === id ? null : failedId));
      setPrettifyFailedId((failedId) => (failedId === id ? null : failedId));
      setPartialTranscript(null);
      commitTranslations(new Map());
      translationQueueRef.current = [];
      translationTokenRef.current += 1;
      persistedTranslationsRef.current = new Map();
      setPersistedReady(true);
      setClearPending(false);
      await refreshSessions();
    } catch (error) {
      if (activeIdRef.current === id) setError(String(error));
      throw error;
    }
  }, [
    activeIdRef,
    commitTranslations,
    persistedTranslationsRef,
    refreshSessions,
    setClearPending,
    setCraftFailedId,
    setError,
    setMfu,
    setPartialTranscript,
    setPendingPrettify,
    setPersistedReady,
    setPrettifiedText,
    setPrettifyFailedId,
    setWindows,
    translationQueueRef,
    translationTokenRef,
  ]);

  return { confirmDelete, confirmClear };
}
