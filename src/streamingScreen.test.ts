import { describe, expect, it } from "vitest";
import type { LiveCaptureSnapshot, StreamingSession } from "./ipc";
import {
  INITIAL_STREAMING_SCREEN,
  liveSessionId,
  openProposal,
  streamingScreenReducer,
  streamingWidgetStatus,
  type StreamingScreenAction,
  type StreamingScreenState,
} from "./streamingScreen";
import { plainTranscript } from "./streamingText";

function run(
  actions: StreamingScreenAction[],
  state: StreamingScreenState = INITIAL_STREAMING_SCREEN,
) {
  return actions.reduce(streamingScreenReducer, state);
}

function phrase(index: number, text = `phrase ${index}`) {
  return {
    window_index: index,
    start_ms: index * 1000,
    end_ms: (index + 1) * 1000,
    text,
    language: "en",
    outcome_ok: true,
  };
}

function session(
  id: number,
  extra: Partial<StreamingSession> = {},
): StreamingSession {
  return {
    id,
    title: `Meeting ${id}`,
    created_at_ms: 0,
    updated_at_ms: 0,
    status: "stopped",
    windows: [phrase(0)],
    translation_enabled: false,
    ...extra,
  };
}

function capture(
  revision: number,
  phase: LiveCaptureSnapshot["phase"],
  sessionId: number | null,
  extra: Partial<LiveCaptureSnapshot> = {},
): StreamingScreenAction {
  return {
    type: "capture",
    snapshot: {
      phase,
      session_id: sessionId,
      source: "streaming",
      generation: 1,
      revision,
      error: null,
      ...extra,
    },
  };
}

const opened = (id: number, extra?: Partial<StreamingSession>) =>
  ({ type: "opened", session: session(id, extra) }) as const;

describe("streamingScreenReducer", () => {
  it("ignores phrases, partial text and errors of another meeting", () => {
    const state = run([opened(1)]);

    const next = run(
      [
        { type: "window", id: 2, window: phrase(1) },
        { type: "partial", id: 2, text: "elsewhere" },
        { type: "error", id: 2, error: "elsewhere" },
      ],
      state,
    );

    expect(next).toEqual(state);
  });

  it("marks the MFU outdated and drops the cleaned text on new speech", () => {
    const mfu = {
      summary: "s",
      decisions: "",
      action_items: "",
      open_questions: "",
      participants: "",
      outdated: false,
    };
    const before = run([opened(1, { mfu, prettified_text: "clean" })]);

    const silent = run(
      [{ type: "window", id: 1, window: phrase(1, " ") }],
      before,
    );
    const spoken = run([{ type: "window", id: 1, window: phrase(1) }], before);

    expect(silent.prettified).toBe("clean");
    expect(silent.mfu?.outdated).toBe(false);
    expect(spoken.prettified).toBeNull();
    expect(spoken.mfu?.outdated).toBe(true);
  });

  it("keeps the MFU and phrases when the open meeting is resumed", () => {
    const before = run([opened(1, { prettified_text: "clean" })]);

    const { id, title, ...rest } = session(1);
    const after = run(
      [{ type: "started", summary: { id, title, ...rest } }],
      before,
    );

    expect(after.windows).toEqual(before.windows);
    expect(after.prettified).toBe("clean");
  });

  it("follows only newer snapshots", () => {
    const state = run([
      opened(1),
      capture(2, "capturing", 1),
      capture(1, "idle", null),
    ]);

    expect(liveSessionId(state)).toBe(1);
  });

  it("keeps the audio sources that arrive before the start is confirmed", () => {
    const sources = { session_id: 1, mic: true, system_audio: true };
    const { id, title, ...rest } = session(1);

    const state = run([
      capture(1, "capturing", 1),
      { type: "sources", sources },
      { type: "started", summary: { id, title, ...rest } },
    ]);

    expect(state.sources).toEqual(sources);
  });

  it("does not take a Recorder capture for a meeting", () => {
    const state = run([
      opened(1),
      capture(1, "capturing", 1, { source: "recorder" }),
    ]);

    expect(liveSessionId(state)).toBeNull();
    expect(streamingWidgetStatus(state).label).toBe("Finished");
  });

  it("shows a live meeting that was still being read with its new phrases", () => {
    const state = run([
      capture(1, "capturing", 1),
      { type: "window", id: 1, window: phrase(1) },
      { type: "liveLoaded", session: session(1) },
    ]);

    expect(state.title).toBe("Meeting 1");
    expect(state.windows.map((w) => w.window_index)).toEqual([0, 1]);
  });

  it("shows a model result only in the meeting it belongs to", () => {
    const working = run([
      opened(1),
      { type: "workStarted", id: 1, kind: "craft", now: 5 },
      opened(2),
    ]);
    expect(streamingWidgetStatus(working).label).toBe("Finished");

    const done = run(
      [{ type: "workDone", id: 1, result: { prettified: "wrong place" } }],
      working,
    );
    const failed = run(
      [{ type: "workFailed", id: 1, kind: "craft", error: "no memory" }],
      working,
    );

    expect(done.prettified).toBeNull();
    expect(done.work).toBeNull();
    expect(failed.error).toBeNull();
    expect(streamingWidgetStatus(run([opened(1)], failed)).label).toBe(
      "MFU Failed",
    );
  });

  describe("a Prettify proposal", () => {
    const { windows } = session(1);
    const proposal = { original: plainTranscript(windows), cleaned: "Hi." };
    const waiting = run([opened(1), { type: "workDone", id: 1, proposal }]);

    it("waits with its meeting, also when another one gets its own", () => {
      const second = run(
        [opened(2), { type: "workDone", id: 2, proposal }],
        waiting,
      );
      expect(openProposal(run([opened(2)], waiting))).toBeNull();
      expect(openProposal(second)).toEqual(proposal);
      expect(openProposal(run([opened(1)], second))).toEqual(proposal);
    });

    it("is not shown over speech that came later, wherever the user was", () => {
      const live = run([capture(1, "capturing", 1)], waiting);
      expect(openProposal(live)).toBeNull();

      const continued = session(1, { windows: [...windows, phrase(9)] });
      const back = run([{ type: "opened", session: continued }], waiting);
      expect(openProposal(back)).toBeNull();
    });
  });

  it("forgets the failure of an earlier job when its meeting is captured again", () => {
    const failed = run([
      opened(1),
      { type: "workFailed", id: 1, kind: "craft", error: "no memory" },
      opened(2),
    ]);

    const next = run([capture(1, "capturing", 1), opened(1)], failed);

    expect(next.failures).toEqual({});
  });

  it("says why a job failed when its meeting is opened again", () => {
    const failed = run([
      opened(2),
      { type: "workFailed", id: 1, kind: "prettify", error: "no memory" },
    ]);
    expect(failed.error).toBeNull();
    expect(run([opened(1)], failed).error).toBe("no memory");
  });
});
