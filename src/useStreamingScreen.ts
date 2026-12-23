import { useCallback, useEffect, useReducer, useRef } from "react";
import {
  acceptStreamingPrettify,
  clearStreamingSession,
  createStreamingSession,
  deleteStreamingSession,
  generateStreamingMfu,
  generateStreamingPrettify,
  getLiveCaptureSnapshot,
  onLiveCaptureState,
  onStreamingError,
  onStreamingPartial,
  onStreamingSessionEnded,
  onStreamingSources,
  onStreamingWindow,
  openStreamingSession,
  renameStreamingSession,
  revertStreamingPrettify,
  setStreamingTranslationEnabled,
  setStreamingTranslationTargetLanguage,
  startStreamingSession,
  stopStreamingSession,
  type StreamingSession,
} from "./ipc";
import {
  INITIAL_STREAMING_SCREEN,
  isStreamingCaptureRunning,
  liveSessionId,
  streamingScreenReducer,
  type LlmWorkKind,
  type StreamingScreenAction,
} from "./streamingScreen";
import { plainTranscript } from "./streamingText";
import { useIpcListeners } from "./useIpcListeners";
import { useStreamingEdits } from "./useStreamingEdits";
import { useStreamingSessionLibrary } from "./useStreamingSessionLibrary";
import { useStreamingTranslationController } from "./useStreamingTranslationController";

/** State and actions of the Meeting screen. Rust owns capture; this follows it. */
export function useStreamingScreen({
  settingsOpen,
}: {
  settingsOpen: boolean;
}) {
  const [state, dispatch] = useReducer(
    streamingScreenReducer,
    INITIAL_STREAMING_SCREEN,
  );
  // Read after an await, where the render's own `state` is out of date.
  const stateRef = useRef(state);
  stateRef.current = state;
  const { sessions, sessionsHydrated, refreshSessions } =
    useStreamingSessionLibrary();
  const translation = useStreamingTranslationController({
    settingsOpen,
    activeId: state.id,
    windows: state.windows,
  });
  const { resetTranslation } = translation;
  const { editWindow, editMfu, flushEdits } = useStreamingEdits(
    stateRef,
    dispatch,
  );
  // The latest request decides what is on screen, however late others finish.
  const requestRef = useRef(0);

  const showError = useCallback(
    (reason: unknown, id?: number) =>
      dispatch({
        type: "error",
        error: reason === null ? null : String(reason),
        id,
      }),
    [],
  );

  const resetTranslationFrom = useCallback(
    (session: Partial<StreamingSession>) =>
      resetTranslation({
        enabled: session.translation_enabled ?? false,
        language: session.translation_target_language ?? "ru",
      }),
    [resetTranslation],
  );

  const loadLiveMeeting = useCallback(async () => {
    const { capture } = stateRef.current;
    const id = liveSessionId(stateRef.current);
    if (capture === null || id === null) return;
    const request = ++requestRef.current;
    try {
      const session = await openStreamingSession(id);
      if (request !== requestRef.current) return;
      if (liveSessionId(stateRef.current) !== id) return;
      dispatch({ type: "liveLoaded", session, now: Date.now() });
      resetTranslationFrom(session);
    } catch (reason) {
      if (request === requestRef.current) showError(reason);
    }
  }, [resetTranslationFrom, showError]);

  // Subscribing first and ordering snapshots by revision leaves no gap between
  // the subscription and the query.
  useIpcListeners(
    () => [
      () =>
        onLiveCaptureState((snapshot) =>
          dispatch({ type: "capture", snapshot, now: Date.now() }),
        ),
    ],
    (reason) =>
      showError(
        `Meeting status could not be loaded; switch away and back to retry: ${String(reason)}`,
      ),
    async () => {
      const snapshot = await getLiveCaptureSnapshot();
      const action = { type: "capture", snapshot, now: Date.now() } as const;
      dispatch(action);
      stateRef.current = streamingScreenReducer(stateRef.current, action);
      await loadLiveMeeting();
    },
  );
  useIpcListeners(
    () => [
      () =>
        onStreamingWindow((window) =>
          dispatch({ type: "window", id: window.session_id, window }),
        ),
      () =>
        onStreamingSources((sources) => dispatch({ type: "sources", sources })),
      () =>
        onStreamingSessionEnded(({ session_id }) => {
          dispatch({ type: "ended", id: session_id });
          // The store can be busy for a moment; the list refreshes later too.
          void refreshSessions().catch(() => undefined);
        }),
      () =>
        onStreamingPartial(({ session_id, text }) =>
          dispatch({ type: "partial", id: session_id, text }),
        ),
      () =>
        onStreamingError(({ session_id, message }) =>
          showError(message, session_id),
        ),
    ],
    (reason) =>
      showError(
        `Live updates are unavailable; switch away and back to retry: ${String(reason)}`,
      ),
  );

  const open = useCallback(
    async (id: number) => {
      const request = ++requestRef.current;
      showError(null);
      try {
        await flushEdits();
        const session = await openStreamingSession(id);
        if (request !== requestRef.current) return;
        const isSwitch = session.id !== stateRef.current.id;
        dispatch({ type: "opened", session });
        if (isSwitch) resetTranslationFrom(session);
      } catch (reason) {
        if (request === requestRef.current) showError(reason);
      }
    },
    [flushEdits, resetTranslationFrom, showError],
  );

  const isInitialized = state.capture !== null && sessionsHydrated;
  useEffect(() => {
    if (!isInitialized || requestRef.current > 0) return;
    const newest = sessions[0];
    if (stateRef.current.id === null && newest) void open(newest.id);
    // Later changes of the list never open anything by themselves.
    else requestRef.current += 1;
  }, [isInitialized, open, sessions]);

  const create = useCallback(async () => {
    requestRef.current += 1;
    showError(null);
    dispatch({ type: "pending", pending: "create" });
    try {
      const summary = await createStreamingSession();
      dispatch({ type: "created", summary });
      resetTranslationFrom({ ...summary, translation_enabled: false });
      await refreshSessions();
    } catch (reason) {
      showError(reason);
    } finally {
      dispatch({ type: "pending", pending: null });
    }
  }, [refreshSessions, resetTranslationFrom, showError]);

  const { translationEnabled, targetLanguage } = translation;
  /** Continues the open meeting, or starts a new one when none is open. */
  const start = useCallback(async () => {
    const resumedId = stateRef.current.id;
    const request = ++requestRef.current;
    showError(null);
    dispatch({ type: "pending", pending: "start" });
    try {
      await flushEdits();
      const summary = await startStreamingSession(resumedId ?? undefined);
      if (resumedId === null) {
        // Chosen before the meeting existed. Capture goes on if saving fails.
        await Promise.all([
          setStreamingTranslationTargetLanguage(summary.id, targetLanguage),
          setStreamingTranslationEnabled(summary.id, translationEnabled),
        ]).catch(() => undefined);
      }
      // Another meeting opened meanwhile stays on screen.
      if (request === requestRef.current) {
        // Rust reports the capture first, and the screen follows it at once.
        const isShown = stateRef.current.id === summary.id;
        dispatch({ type: "started", summary });
        if (!isShown) resetTranslation({});
      }
      await refreshSessions();
    } catch (reason) {
      showError(reason);
    } finally {
      dispatch({ type: "pending", pending: null });
    }
  }, [
    flushEdits,
    refreshSessions,
    resetTranslation,
    showError,
    targetLanguage,
    translationEnabled,
  ]);

  const stop = useCallback(async () => {
    showError(null);
    dispatch({ type: "pending", pending: "stop" });
    try {
      await stopStreamingSession();
    } catch (reason) {
      showError(reason);
    } finally {
      dispatch({ type: "pending", pending: null });
    }
  }, [showError]);

  const rename = useCallback(
    async (id: number, title: string) => {
      await renameStreamingSession(id, title);
      dispatch({ type: "renamed", id, title });
      await refreshSessions();
    },
    [refreshSessions],
  );

  /** Rejects on failure, so that the dialog offers to try again. */
  const remove = useCallback(
    async (id: number) => {
      showError(null);
      try {
        await deleteStreamingSession(id);
        if (stateRef.current.id === id) resetTranslation({ enabled: false });
        dispatch({ type: "deleted", id });
        await refreshSessions();
      } catch (reason) {
        showError(reason);
        throw reason;
      }
    },
    [refreshSessions, resetTranslation, showError],
  );

  /** Rejects on failure, so that the dialog offers to try again. */
  const clear = useCallback(
    async (id: number) => {
      showError(null);
      try {
        await flushEdits();
        const session = await clearStreamingSession(id);
        if (stateRef.current.id !== id) return;
        dispatch({ type: "cleared", session });
        resetTranslation({ nothingStored: true });
      } catch (reason) {
        showError(reason, id);
        throw reason;
      }
      await refreshSessions();
    },
    [flushEdits, refreshSessions, resetTranslation, showError],
  );

  /** Runs one model job for the open meeting and shows its result there. */
  const runLlmWork = useCallback(
    async (
      kind: LlmWorkKind,
      job: (id: number) => Promise<ResultOfWork>,
      isReported = true,
    ) => {
      const { id } = stateRef.current;
      if (id === null) return;
      dispatch({ type: "workStarted", id, kind, now: Date.now() });
      try {
        await flushEdits();
        dispatch({ type: "workDone", id, result: await job(id) });
      } catch (reason) {
        if (isReported)
          dispatch({ type: "workFailed", id, kind, error: String(reason) });
        else {
          dispatch({ type: "workDone", id });
          showError(reason, id);
        }
      }
    },
    [flushEdits, showError],
  );

  const craftMfu = useCallback(
    () =>
      runLlmWork("craft", async (id) => ({
        mfu: (await generateStreamingMfu(id)).mfu ?? null,
      })),
    [runLlmWork],
  );
  const prettify = useCallback(() => {
    const original = plainTranscript(stateRef.current.windows);
    return runLlmWork("prettify", async (id) => ({
      proposal: { original, cleaned: await generateStreamingPrettify(id) },
    }));
  }, [runLlmWork]);
  const acceptPrettify = useCallback(async () => {
    const { proposal } = stateRef.current;
    if (!proposal) return;
    const accept = async (id: number) => ({
      prettified:
        (await acceptStreamingPrettify(id, proposal.cleaned)).prettified_text ??
        null,
      proposal: null,
    });
    await runLlmWork("prettify", accept, false);
  }, [runLlmWork]);
  const revertPrettify = useCallback(
    () =>
      runLlmWork(
        "prettify",
        async (id) => ({
          prettified:
            (await revertStreamingPrettify(id)).prettified_text ?? null,
        }),
        false,
      ),
    [runLlmWork],
  );
  const cancelPrettify = useCallback(
    () => dispatch({ type: "proposalCancelled" }),
    [],
  );

  return {
    state,
    isRunning: isStreamingCaptureRunning(state),
    liveId: liveSessionId(state),
    sessions,
    translation,
    showError,
    open,
    create,
    start,
    stop,
    rename,
    remove,
    clear,
    editWindow,
    editMfu,
    craftMfu,
    prettify,
    acceptPrettify,
    revertPrettify,
    cancelPrettify,
  };
}

export type StreamingScreen = ReturnType<typeof useStreamingScreen>;

type ResultOfWork = Extract<
  StreamingScreenAction,
  { type: "workDone" }
>["result"];
