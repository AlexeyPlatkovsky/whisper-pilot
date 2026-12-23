import type {
  LiveCaptureSnapshot,
  StreamingMfu,
  StreamingSession,
  StreamingSessionSummary,
  StreamingSources,
  StreamingWindow,
} from "./ipc";
import {
  isLiveCaptureActive,
  reconcileLiveCaptureSnapshot,
} from "./liveCaptureState";
import {
  resolveStreamingWidgetStatus,
  type StreamingWidgetState,
} from "./streamingStatus";
import { plainTranscript, upsertWindow } from "./streamingText";

export type LlmWorkKind = "craft" | "prettify";

/** The open meeting. Everything here changes together with `id`. */
interface OpenMeeting {
  id: number | null;
  title: string;
  windows: StreamingWindow[];
  partial: string;
  mfu: StreamingMfu | null;
  prettified: string | null;
}

/** A cleaned text that the user has not accepted yet. */
interface PrettifyProposal {
  original: string;
  cleaned: string;
}

/** What model jobs left for each meeting, by its id. */
export interface JobOutcomes {
  proposals: Record<number, PrettifyProposal>;
  /** Without a kind it says nothing about the state of the meeting. */
  failures: Record<number, { kind: LlmWorkKind | null; error: string }>;
}

export interface StreamingScreenState extends OpenMeeting, JobOutcomes {
  /** Last snapshot from Rust; null until the first one arrives. */
  capture: LiveCaptureSnapshot | null;
  /** What the latest capture records, and in which meeting. */
  sources: StreamingSources | null;
  pending: "create" | "start" | "stop" | null;
  work: { id: number; kind: LlmWorkKind; startedAt: number } | null;
  error: string | null;
}

export type StreamingScreenAction =
  | { type: "opened"; session: StreamingSession }
  | { type: "liveLoaded"; session: StreamingSession }
  | { type: "created" | "started"; summary: StreamingSessionSummary }
  | { type: "cleared"; session: StreamingSession }
  | { type: "deleted"; id: number }
  | { type: "renamed"; id: number; title: string }
  | { type: "window"; id: number; window: StreamingWindow }
  | { type: "windowEdited"; id: number; index: number; text: string }
  | { type: "mfuEdited"; id: number; mfu: StreamingMfu }
  | { type: "partial"; id: number; text: string }
  | { type: "sources"; sources: StreamingSources }
  | { type: "ended"; id: number }
  | { type: "capture"; snapshot: LiveCaptureSnapshot }
  | { type: "pending"; pending: StreamingScreenState["pending"] }
  | { type: "workStarted"; id: number; kind: LlmWorkKind; now: number }
  | {
      type: "workFailed";
      id: number;
      kind: LlmWorkKind | null;
      error: string;
    }
  | {
      type: "workDone";
      id: number;
      result?: Partial<OpenMeeting>;
      proposal?: PrettifyProposal | null;
    }
  | { type: "proposalCancelled" }
  /** With an `id`, only the meeting it is about shows the error. */
  | { type: "error"; error: string | null; id?: number };

const NO_MEETING: OpenMeeting = {
  id: null,
  title: "Meeting",
  windows: [],
  partial: "",
  mfu: null,
  prettified: null,
};

export const INITIAL_STREAMING_SCREEN: StreamingScreenState = {
  ...NO_MEETING,
  capture: null,
  sources: null,
  pending: null,
  work: null,
  proposals: {},
  failures: {},
  error: null,
};

/** The meeting being captured right now, if any. */
export function liveSessionId(state: StreamingScreenState): number | null {
  const { capture } = state;
  return isMeetingCapture(capture) && isLiveCaptureActive(capture)
    ? capture!.session_id
    : null;
}

/** The cleaned text of the open meeting that waits for an answer. When more was
 * said since, also while this screen was closed, it would hide that. */
export function openProposal(state: StreamingScreenState) {
  const { id, windows, proposals } = state;
  if (id === null || id === liveSessionId(state)) return null;
  const proposal = proposals[id];
  return proposal?.original === plainTranscript(windows) ? proposal : null;
}

export function isStreamingCaptureRunning(state: StreamingScreenState) {
  return isMeetingCapture(state.capture) && isLiveCaptureActive(state.capture);
}

function isMeetingCapture(capture: LiveCaptureSnapshot | null) {
  return capture !== null && (capture.source ?? "streaming") === "streaming";
}

export function streamingWidgetStatus(state: StreamingScreenState) {
  return resolveStreamingWidgetStatus(widgetState(state));
}

function widgetState(state: StreamingScreenState): StreamingWidgetState {
  const { id, work, failures } = state;
  if (id !== null && id === liveSessionId(state))
    return state.capture?.phase === "starting" ? "starting" : "on-air";
  if (state.pending === "create") return "starting";
  if (id === null) return "ready";
  if (work?.id === id)
    return work.kind === "craft" ? "crafting" : "prettifying";
  const failed = failures[id]?.kind;
  if (failed) return failed === "craft" ? "mfu-failed" : "prettify-failed";
  return state.windows.length > 0 ? "finished" : "ready";
}

function meetingFrom(session: StreamingSession): OpenMeeting {
  return {
    ...NO_MEETING,
    id: session.id,
    title: session.title,
    windows: session.windows,
    mfu: session.mfu ?? null,
    prettified: session.prettified_text ?? null,
  };
}

function without<T>(byId: Record<number, T>, id: number): Record<number, T> {
  const others = { ...byId };
  delete others[id];
  return others;
}

function forgetWork(
  { proposals, failures }: StreamingScreenState,
  id: number,
): JobOutcomes {
  return {
    proposals: without(proposals, id),
    failures: without(failures, id),
  };
}

export function streamingScreenReducer(
  state: StreamingScreenState,
  action: StreamingScreenAction,
): StreamingScreenState {
  switch (action.type) {
    case "opened": {
      const isReopened = state.id === action.session.id;
      return {
        ...state,
        ...meetingFrom(action.session),
        partial: isReopened ? state.partial : "",
        error: state.failures[action.session.id]?.error ?? state.error,
      };
    }
    case "liveLoaded": {
      const { session } = action;
      if (state.id !== session.id || liveSessionId(state) !== session.id)
        return state;
      return {
        ...state,
        ...meetingFrom(session),
        partial: state.partial,
        // Phrases may have arrived while the meeting was being read.
        windows: state.windows.reduce(upsertWindow, session.windows),
      };
    }
    case "created":
      return {
        ...state,
        ...NO_MEETING,
        id: action.summary.id,
        title: action.summary.title,
      };
    case "started": {
      const { id, title } = action.summary;
      const meeting = state.id === id ? {} : NO_MEETING;
      return {
        ...state,
        ...meeting,
        id,
        title,
        partial: "",
        ...forgetWork(state, id),
      };
    }
    case "cleared": {
      if (state.id !== action.session.id) return state;
      return {
        ...state,
        ...meetingFrom(action.session),
        ...forgetWork(state, action.session.id),
      };
    }
    case "deleted": {
      const others = { ...state, ...forgetWork(state, action.id) };
      return state.id === action.id ? { ...others, ...NO_MEETING } : others;
    }
    case "renamed":
      return state.id === action.id ? { ...state, title: action.title } : state;
    case "window": {
      if (state.id !== action.id) return state;
      const windows = upsertWindow(state.windows, action.window);
      if (!action.window.text.trim()) return { ...state, windows, partial: "" };
      // The store drops or outdates the derived text in the same way.
      const mfu = state.mfu && { ...state.mfu, outdated: true };
      return {
        ...state,
        windows,
        mfu,
        partial: "",
        prettified: null,
      };
    }
    case "windowEdited": {
      if (state.id !== action.id) return state;
      const windows = state.windows.map((window) =>
        window.window_index === action.index
          ? { ...window, text: action.text }
          : window,
      );
      return { ...state, windows };
    }
    case "mfuEdited":
      return state.id === action.id ? { ...state, mfu: action.mfu } : state;
    case "partial":
      return state.id === action.id
        ? { ...state, partial: action.text }
        : state;
    case "sources":
      return { ...state, sources: action.sources };
    case "ended":
      return state.id === action.id ? { ...state, partial: "" } : state;
    case "capture":
      return withCapture(state, action.snapshot);
    case "pending":
      return { ...state, pending: action.pending };
    case "workStarted": {
      const { id, kind, now } = action;
      return {
        ...state,
        work: { id, kind, startedAt: now },
        failures: without(state.failures, id),
        error: null,
      };
    }
    case "workFailed": {
      const { id, kind, error } = action;
      return {
        ...state,
        work: null,
        failures: { ...state.failures, [id]: { kind, error } },
        error: state.id === id ? error : state.error,
      };
    }
    case "workDone":
      return {
        ...state,
        ...(state.id === action.id && action.result),
        ...(action.proposal !== undefined && {
          proposals: action.proposal
            ? { ...state.proposals, [action.id]: action.proposal }
            : without(state.proposals, action.id),
        }),
        work: null,
      };
    case "proposalCancelled":
      return state.id === null
        ? state
        : { ...state, proposals: without(state.proposals, state.id) };
    case "error":
      return action.id === undefined || action.id === state.id
        ? { ...state, error: action.error }
        : state;
  }
}

function withCapture(
  state: StreamingScreenState,
  incoming: LiveCaptureSnapshot,
): StreamingScreenState {
  const capture = reconcileLiveCaptureSnapshot(state.capture, incoming);
  if (capture === state.capture) return state;
  const next = { ...state, capture };
  const liveId = liveSessionId(next);
  next.id ??= liveId;
  // What went wrong before it was continued is over.
  if (liveId !== null && capture.phase === "capturing" && next.failures[liveId])
    next.failures = without(next.failures, liveId);
  if (
    isMeetingCapture(capture) &&
    capture.phase === "error" &&
    capture.error &&
    capture.session_id === next.id
  )
    next.error = capture.error;
  return next;
}
