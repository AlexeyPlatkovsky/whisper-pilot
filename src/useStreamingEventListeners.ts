import {
  useEffect,
  type Dispatch,
  type MutableRefObject,
  type SetStateAction,
} from "react";
import {
  onStreamingError,
  onStreamingPartial,
  onStreamingSessionEnded,
  onStreamingSources,
  onStreamingWindow,
  type StreamingWindow,
} from "./ipc";
import { upsertWindow } from "./streamingText";

type PartialTranscript = { text: string } | null;

export function useStreamingEventListeners({
  activeIdRef,
  setActiveId,
  setWindows,
  onNewSpeech,
  setPartialTranscript,
  setSources,
  setError,
  refreshSessions,
}: {
  activeIdRef: MutableRefObject<number | null>;
  setActiveId: Dispatch<SetStateAction<number | null>>;
  setWindows: Dispatch<SetStateAction<StreamingWindow[]>>;
  /** The open meeting got a phrase that its derived text does not cover. */
  onNewSpeech: () => void;
  setPartialTranscript: Dispatch<SetStateAction<PartialTranscript>>;
  setSources: Dispatch<
    SetStateAction<{ mic: boolean; system_audio: boolean } | null>
  >;
  setError: Dispatch<SetStateAction<string | null>>;
  refreshSessions: () => Promise<void>;
}) {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: (() => void)[] = [];
    const dispose = () => {
      for (const unlisten of unlisteners.splice(0)) unlisten();
    };
    const subscribe = async (registration: Promise<() => void>) => {
      const unlisten = await registration;
      if (cancelled) {
        unlisten();
        return false;
      }
      unlisteners.push(unlisten);
      return true;
    };
    void (async () => {
      try {
        if (
          !(await subscribe(
            onStreamingWindow((incoming) => {
              if (cancelled) return;
              setActiveId((current) => {
                if (current === incoming.session_id) {
                  setWindows((windows) => upsertWindow(windows, incoming));
                  if (incoming.text.trim()) onNewSpeech();
                  setPartialTranscript(null);
                }
                return current;
              });
            }),
          ))
        ) {
          return;
        }
        if (
          !(await subscribe(
            onStreamingSources((incoming) => {
              if (cancelled) return;
              setSources({
                mic: incoming.mic,
                system_audio: incoming.system_audio,
              });
            }),
          ))
        ) {
          return;
        }
        if (
          !(await subscribe(
            onStreamingSessionEnded((incoming) => {
              if (cancelled) return;
              if (activeIdRef.current === incoming.session_id) {
                setPartialTranscript(null);
              }
              // Session-ended can arrive while the store is briefly busy. Keep
              // the event handler fire-and-forget without leaking a rejection.
              void refreshSessions().catch(() => undefined);
            }),
          ))
        ) {
          return;
        }
        if (
          !(await subscribe(
            onStreamingPartial((incoming) => {
              if (cancelled) return;
              if (activeIdRef.current !== incoming.session_id) return;
              setPartialTranscript({ text: incoming.text });
            }),
          ))
        ) {
          return;
        }
        if (
          !(await subscribe(
            onStreamingError((incoming) => {
              if (cancelled) return;
              if (activeIdRef.current === incoming.session_id)
                setError(incoming.message);
            }),
          ))
        ) {
          return;
        }
      } catch (reason) {
        dispose();
        if (!cancelled)
          setError(
            `Live updates are unavailable; switch away and back to retry: ${String(reason)}`,
          );
      }
    })();
    return () => {
      cancelled = true;
      dispose();
    };
  }, [
    activeIdRef,
    refreshSessions,
    setActiveId,
    setError,
    setPartialTranscript,
    setSources,
    setWindows,
  ]);
}
