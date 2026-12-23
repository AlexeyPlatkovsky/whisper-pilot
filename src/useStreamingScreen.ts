import {
  useCallback,
  useEffect,
  useReducer,
  useRef,
  type RefObject,
} from "react";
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
  openProposal,
  type JobOutcomes,
  streamingScreenReducer,
  type LlmWorkKind,
  type StreamingScreenAction,
} from "./streamingScreen";
import { isCancelledStart } from "./liveCaptureState";
import { plainTranscript } from "./streamingText";
import { useIpcListeners } from "./useIpcListeners";
import { useStreamingEdits } from "./useStreamingEdits";
import { useStreamingSessionLibrary } from "./useStreamingSessionLibrary";
import { useStreamingTranslationController } from "./useStreamingTranslationController";

/** A model job of a meeting. It goes on while another mode is on screen. */
export interface StreamingLlmWork {
  id: number;
  kind: LlmWorkKind;
  startedAt: number;
  outcome: Promise<StreamingScreenAction[]>;
}

type WorkResult = Pick<
  Extract<StreamingScreenAction, { type: "workDone" }>,
  "result" | "proposal"
>;

/** The running model job and what earlier ones left. */
export interface StreamingJobs extends JobOutcomes {
  running: StreamingLlmWork | null;
}

export const NO_JOBS: StreamingJobs = {
  running: null,
  proposals: {},
  failures: {},
};

/** State and actions of the Meeting screen. Rust owns capture; this follows it. */
export function useStreamingScreen({
  settingsOpen,
  jobsRef,
}: {
  settingsOpen: boolean;
  /** Outlives the screen, which goes away with the mode. */
  jobsRef: RefObject<StreamingJobs>;
}) {
  const [state, dispatch] = useReducer(
    streamingScreenReducer,
    jobsRef.current,
    ({ proposals, failures }) => ({
      ...INITIAL_STREAMING_SCREEN,
      proposals,
      failures,
    }),
  );
  const { proposals, failures } = state;
  useEffect(() => {
    jobsRef.current = { ...jobsRef.current, proposals, failures };
  }, [failures, jobsRef, proposals]);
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
      dispatch({ type: "liveLoaded", session });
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
          dispatch({ type: "capture", snapshot }),
        ),
    ],
    (reason) =>
      showError(
        `Meeting status could not be loaded; switch away and back to retry: ${String(reason)}`,
      ),
    async () => {
      const snapshot = await getLiveCaptureSnapshot();
      const action = { type: "capture", snapshot } as const;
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
      if (!isCancelledStart(reason)) showError(reason);
      // Rust may have created the meeting before it failed.
      await refreshSessions().catch(() => undefined);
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

  const isMountedRef = useRef(false);
  /** Shows a job until it ends, and then its outcome. */
  const followWork = useCallback(
    async (work: StreamingLlmWork) => {
      const { id, kind, startedAt } = work;
      dispatch({ type: "workStarted", id, kind, now: startedAt });
      const outcome = await work.outcome;
      const { current: jobs } = jobsRef;
      if (!isMountedRef.current || jobs.running !== work) return;
      jobsRef.current = { ...jobs, running: null };
      outcome.forEach(dispatch);
    },
    [jobsRef],
  );
  useEffect(() => {
    isMountedRef.current = true;
    const { running } = jobsRef.current;
    if (running) void followWork(running);
    return () => {
      isMountedRef.current = false;
    };
  }, [followWork, jobsRef]);

  /** Runs one model job for the open meeting and shows its result there. */
  const runLlmWork = useCallback(
    async (
      kind: LlmWorkKind,
      job: (id: number) => Promise<WorkResult>,
      isReported = true,
    ) => {
      const { id } = stateRef.current;
      if (id === null || jobsRef.current.running) return;
      const run = async (): Promise<StreamingScreenAction[]> => {
        try {
          await flushEdits();
          return [{ type: "workDone", id, ...(await job(id)) }];
        } catch (reason) {
          const error = String(reason);
          return isReported
            ? [{ type: "workFailed", id, kind, error }]
            : [
                { type: "workDone", id },
                { type: "error", id, error },
              ];
        }
      };
      const work = { id, kind, startedAt: Date.now(), outcome: run() };
      jobsRef.current = { ...jobsRef.current, running: work };
      await followWork(work);
    },
    [flushEdits, followWork, jobsRef],
  );

  const craftMfu = useCallback(
    () =>
      runLlmWork("craft", async (id) => ({
        result: { mfu: (await generateStreamingMfu(id)).mfu ?? null },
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
    const proposal = openProposal(stateRef.current);
    if (!proposal) return;
    const accept = async (id: number) => {
      const accepted = await acceptStreamingPrettify(id, proposal.cleaned);
      return {
        result: { prettified: accepted.prettified_text ?? null },
        proposal: null,
      };
    };
    await runLlmWork("prettify", accept, false);
  }, [runLlmWork]);
  const revertPrettify = useCallback(
    () =>
      runLlmWork(
        "prettify",
        async (id) => ({
          result: {
            prettified:
              (await revertStreamingPrettify(id)).prettified_text ?? null,
          },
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
    proposal: openProposal(state),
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
