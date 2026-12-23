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
import { upsertWindow } from "./streamingText";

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
  id: number;
  original: string;
  cleaned: string;
}

export interface StreamingScreenState extends OpenMeeting {
  /** Last snapshot from Rust; null until the first one arrives. */
  capture: LiveCaptureSnapshot | null;
  /** When the running capture would have started without earlier pauses. */
  captureStartedAt: number | null;
  /** What the latest capture records, and in which meeting. */
  sources: StreamingSources | null;
  pending: "create" | "start" | "stop" | null;
  work: { id: number; kind: LlmWorkKind; startedAt: number } | null;
  /** Stays when another meeting is opened. */
  proposal: PrettifyProposal | null;
  failedIds: Record<LlmWorkKind, number | null>;
  error: string | null;
}

export type StreamingScreenAction =
  | { type: "opened"; session: StreamingSession }
  | { type: "liveLoaded"; session: StreamingSession; now: number }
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
  | { type: "capture"; snapshot: LiveCaptureSnapshot; now: number }
  | { type: "pending"; pending: StreamingScreenState["pending"] }
  | { type: "workStarted"; id: number; kind: LlmWorkKind; now: number }
  | { type: "workFailed"; id: number; kind: LlmWorkKind; error: string }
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
  captureStartedAt: null,
  sources: null,
  pending: null,
  work: null,
  proposal: null,
  failedIds: { craft: null, prettify: null },
  error: null,
};

/** The meeting being captured right now, if any. */
export function liveSessionId(state: StreamingScreenState): number | null {
  const { capture } = state;
  return isMeetingCapture(capture) && isLiveCaptureActive(capture)
    ? capture!.session_id
    : null;
}

/** The cleaned text of the open meeting that waits for an answer. */
export function openProposal({ id, proposal }: StreamingScreenState) {
  return proposal?.id === id ? proposal : null;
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
  const { id, work, failedIds } = state;
  if (id !== null && id === liveSessionId(state))
    return state.capture?.phase === "starting" ? "starting" : "on-air";
  if (state.pending === "create") return "starting";
  if (id === null) return "ready";
  if (work?.id === id)
    return work.kind === "craft" ? "crafting" : "prettifying";
  if (failedIds.craft === id) return "mfu-failed";
  if (failedIds.prettify === id) return "prettify-failed";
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

function spokenMs(windows: StreamingWindow[]) {
  return windows.at(-1)?.end_ms ?? 0;
}

/** The outcome of earlier model jobs, without that of one meeting. */
function forgetWork(
  { failedIds: { craft, prettify }, proposal }: StreamingScreenState,
  id: number,
): Pick<StreamingScreenState, "failedIds" | "proposal"> {
  return {
    failedIds: {
      craft: craft === id ? null : craft,
      prettify: prettify === id ? null : prettify,
    },
    proposal: proposal?.id === id ? null : proposal,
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
      };
    }
    case "liveLoaded": {
      const { session, now } = action;
      if (state.id !== session.id || liveSessionId(state) !== session.id)
        return state;
      return {
        ...state,
        ...meetingFrom(session),
        partial: state.partial,
        // Phrases may have arrived while the meeting was being read.
        windows: state.windows.reduce(upsertWindow, session.windows),
        captureStartedAt: now - spokenMs(session.windows),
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
        proposal: openProposal(state) ? null : state.proposal,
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
      return withCapture(state, action.snapshot, action.now);
    case "pending":
      return { ...state, pending: action.pending };
    case "workStarted": {
      const { id, kind, now } = action;
      return {
        ...state,
        work: { id, kind, startedAt: now },
        failedIds: {
          ...state.failedIds,
          [kind]: state.failedIds[kind] === id ? null : state.failedIds[kind],
        },
        error: null,
      };
    }
    case "workFailed":
      return {
        ...state,
        work: null,
        failedIds: { ...state.failedIds, [action.kind]: action.id },
        error: state.id === action.id ? action.error : state.error,
      };
    case "workDone":
      return {
        ...state,
        ...(state.id === action.id && action.result),
        ...(action.proposal !== undefined && { proposal: action.proposal }),
        work: null,
      };
    case "proposalCancelled":
      return { ...state, proposal: null };
    case "error":
      return action.id === undefined || action.id === state.id
        ? { ...state, error: action.error }
        : state;
  }
}

function withCapture(
  state: StreamingScreenState,
  incoming: LiveCaptureSnapshot,
  now: number,
): StreamingScreenState {
  const capture = reconcileLiveCaptureSnapshot(state.capture, incoming);
  if (capture === state.capture) return state;
  const next = { ...state, capture };
  if (!isStreamingCaptureRunning(next)) next.captureStartedAt = null;
  else if (!isStreamingCaptureRunning(state))
    next.captureStartedAt =
      now - (state.id === capture.session_id ? spokenMs(state.windows) : 0);
  if (next.id === null) next.id = liveSessionId(next);
  if (
    isMeetingCapture(capture) &&
    capture.phase === "error" &&
    capture.error &&
    capture.session_id === next.id
  )
    next.error = capture.error;
  return next;
}
