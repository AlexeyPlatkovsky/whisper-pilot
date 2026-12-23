import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as ipc from "./ipc";
import type { RecorderSession, StreamingSession } from "./ipc";
import { useState } from "react";
import { NO_POLISHING, RecorderView } from "./RecorderView";
import { StreamingView } from "./StreamingView";
import { NO_JOBS } from "./useStreamingScreen";

vi.mock("./ipc", async () => (await import("./test/ipcMock")).mockCreateIpc());

vi.mock("@tauri-apps/api/core", () => ({
  convertFileSrc: (path: string) => path,
}));

const MFU = {
  summary: "Old summary",
  decisions: "",
  action_items: "",
  open_questions: "",
  participants: "",
  outdated: false,
};

const meeting = (extra: Partial<StreamingSession> = {}): StreamingSession => ({
  id: 1,
  title: "Standup",
  created_at_ms: 1,
  updated_at_ms: 1,
  status: "stopped",
  translation_enabled: false,
  windows: [
    {
      window_index: 0,
      start_ms: 0,
      end_ms: 7000,
      text: "Hello team",
      language: "en",
      outcome_ok: true,
    },
  ],
  mfu: MFU,
  ...extra,
});

const recording: RecorderSession = {
  id: 1,
  title: "Voice note",
  created_at_ms: 1,
  updated_at_ms: 1,
  duration_ms: 5_000,
  status: "completed",
  is_draft: false,
  sample_rate: 48_000,
  audio_path: "/note.caf",
  asr_model_id: "transcription",
  asr_engine: "whisper",
  asr_language: "auto",
  segments: [
    {
      id: 101,
      session_id: 1,
      start_sample: 0,
      end_sample: 48_000,
      text: "Hello note",
      language: "en",
    },
  ],
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => (resolve = done));
  return { promise, resolve };
}

const button = (name: string) => screen.getByRole("button", { name });

/** The part of App that stays while the modes change. */
let jobsRef: { current: typeof NO_JOBS };

async function showMeeting() {
  const view = render(
    <StreamingView
      onClose={vi.fn()}
      onOpenSettings={vi.fn()}
      jobsRef={jobsRef}
    />,
  );
  await screen.findByRole("heading", { name: "Standup" });
  await waitFor(() => expect(button("Craft MFU")).toBeInTheDocument());
  return view;
}

beforeEach(() => {
  vi.clearAllMocks();
  jobsRef = { current: NO_JOBS };
  const { windows: _windows, mfu: _mfu, ...summary } = meeting();
  vi.mocked(ipc.listStreamingSessions).mockResolvedValue([summary]);
  vi.mocked(ipc.openStreamingSession).mockResolvedValue(meeting());
  vi.mocked(ipc.listRecorderSessions).mockResolvedValue([recording]);
  vi.mocked(ipc.openRecorderSession).mockResolvedValue(recording);
});

describe("A model job of a meeting", () => {
  it("goes on while another mode is open and shows its result afterwards", async () => {
    const craft = deferred<StreamingSession>();
    vi.mocked(ipc.generateStreamingMfu).mockReturnValue(craft.promise);
    const view = await showMeeting();
    await userEvent.click(button("Craft MFU"));

    view.unmount();
    await showMeeting();

    expect(screen.getByRole("status")).toHaveTextContent("Crafting MFU");
    expect(screen.getByRole("textbox", { name: "Summary" })).toBeDisabled();
    await act(async () =>
      craft.resolve(meeting({ mfu: { ...MFU, summary: "New summary" } })),
    );
    expect(screen.getByRole("textbox", { name: "Summary" })).toHaveValue(
      "New summary",
    );
    expect(screen.getByRole("status")).toHaveTextContent("Finished");
  });

  it("does not let the meeting continue, because it would miss the new part", async () => {
    vi.mocked(ipc.generateStreamingMfu).mockReturnValue(new Promise(() => {}));
    await showMeeting();
    expect(button("Resume")).toBeEnabled();

    await userEvent.click(button("Craft MFU"));

    expect(button("Resume")).toBeDisabled();
    expect(button("New meeting")).toBeEnabled();
  });

  it("keeps its meeting from being deleted while another one is open", async () => {
    const { windows: _windows, mfu: _mfu, ...summary } = meeting();
    const other = { id: 2, title: "Retro" };
    vi.mocked(ipc.listStreamingSessions).mockResolvedValue([
      summary,
      { ...summary, ...other },
    ]);
    vi.mocked(ipc.openStreamingSession).mockImplementation(async (id) =>
      id === 1 ? meeting() : meeting(other),
    );
    vi.mocked(ipc.generateStreamingMfu).mockReturnValue(new Promise(() => {}));
    await showMeeting();
    await userEvent.click(button("Craft MFU"));

    await userEvent.click(button("Open Retro"));
    await screen.findByRole("heading", { name: "Retro" });

    expect(
      screen.queryByRole("button", { name: "Delete Standup" }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("img", { name: "Crafting MFU" })).toBeVisible();
  });

  it("is not ended by the answer to a Prettify proposal", async () => {
    vi.mocked(ipc.generateStreamingPrettify).mockResolvedValue("Hello, team.");
    vi.mocked(ipc.generateStreamingMfu).mockReturnValue(new Promise(() => {}));
    await showMeeting();
    await userEvent.click(button("Prettify transcript"));
    expect(
      await screen.findByRole("button", { name: "Accept Prettify" }),
    ).toBeEnabled();

    await userEvent.click(button("Craft MFU"));

    expect(button("Accept Prettify")).toBeDisabled();
    expect(button("Cancel Prettify")).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("Crafting MFU");
  });
});

describe("Answering a Prettify proposal", () => {
  it("says that it failed when its meeting is open again, and keeps it", async () => {
    const accept = deferred<StreamingSession>();
    vi.mocked(ipc.generateStreamingPrettify).mockResolvedValue("Hello, team.");
    vi.mocked(ipc.acceptStreamingPrettify).mockImplementation(async () => {
      await accept.promise;
      throw new Error("database is locked");
    });
    const view = await showMeeting();
    await userEvent.click(button("Prettify transcript"));
    await userEvent.click(
      await screen.findByRole("button", { name: "Accept Prettify" }),
    );

    view.unmount();
    await act(async () => accept.resolve(meeting()));
    await showMeeting();

    expect(await screen.findByText(/database is locked/)).toBeInTheDocument();
    expect(button("Accept Prettify")).toBeEnabled();
    expect(screen.getByRole("status")).toHaveTextContent("Finished");
  });
});

describe("A Prettify proposal", () => {
  it("is still there after a visit to another mode", async () => {
    vi.mocked(ipc.generateStreamingPrettify).mockResolvedValue("Hello, team.");
    const view = await showMeeting();
    await userEvent.click(button("Prettify transcript"));
    await screen.findByRole("button", { name: "Accept Prettify" });

    view.unmount();
    await showMeeting();

    expect(button("Accept Prettify")).toBeEnabled();
  });
});

describe("Prettify of a recording", () => {
  const second: RecorderSession = { ...recording, id: 2, title: "Second note" };

  /** The part of App that stays while the modes change. */
  function Modes({ showsRecorder }: { showsRecorder: boolean }) {
    const polishing = useState(NO_POLISHING);
    return showsRecorder ? (
      <RecorderView
        onSelectMeeting={vi.fn()}
        onSelectStreaming={vi.fn()}
        onOpenSettings={vi.fn()}
        meetingTranscriptionActive={false}
        polishing={polishing}
      />
    ) : null;
  }

  beforeEach(() => {
    vi.mocked(ipc.listRecorderSessions).mockResolvedValue([recording, second]);
    vi.mocked(ipc.openRecorderSession).mockImplementation(async (id) =>
      id === 1 ? recording : second,
    );
  });

  it("is not possible while a continued recording starts", async () => {
    vi.mocked(ipc.getMicrophonePermissionStatus).mockResolvedValue(
      "authorized",
    );
    vi.mocked(ipc.startRecorderSession).mockReturnValue(new Promise(() => {}));
    render(<Modes showsRecorder />);
    await waitFor(() => expect(button("Prettify transcript")).toBeEnabled());

    await userEvent.click(button("Continue"));

    expect(button("Prettify transcript")).toBeDisabled();
  });

  it("says why it failed when its recording is open again, whatever came between", async () => {
    vi.mocked(ipc.generateRecorderPolish).mockImplementation(async (id) => {
      throw new Error(`no memory for ${id}`);
    });
    const { rerender } = render(<Modes showsRecorder />);
    await waitFor(() => expect(button("Prettify transcript")).toBeEnabled());
    // Fails while another recording is open, and so does the next one.
    const first = deferred<string>();
    vi.mocked(ipc.generateRecorderPolish).mockImplementationOnce(async () => {
      await first.promise;
      throw new Error("no memory for 1");
    });
    await userEvent.click(button("Prettify transcript"));
    await userEvent.click(button("Open Second note"));
    await screen.findByRole("heading", { name: "Second note" });
    await act(async () => first.resolve(""));
    expect(screen.queryByText(/no memory/)).not.toBeInTheDocument();
    await userEvent.click(button("Prettify transcript"));
    expect(await screen.findByText(/no memory for 2/)).toBeInTheDocument();

    rerender(<Modes showsRecorder={false} />);
    rerender(<Modes showsRecorder />);

    expect(await screen.findByText(/no memory for 1/)).toBeInTheDocument();
  });

  it("blocks Continue, editing and deletion, also after a change of mode", async () => {
    vi.mocked(ipc.generateRecorderPolish).mockReturnValue(
      new Promise(() => {}),
    );
    const { rerender } = render(<Modes showsRecorder />);
    await waitFor(() => expect(button("Prettify transcript")).toBeEnabled());
    await userEvent.click(button("Prettify transcript"));

    rerender(<Modes showsRecorder={false} />);
    rerender(<Modes showsRecorder />);

    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent("Prettifying"),
    );
    expect(button("Continue")).toBeDisabled();
    await userEvent.click(screen.getByText("Hello note"));
    expect(
      screen.getByRole("textbox", { name: "Transcript segment 101" }),
    ).toHaveAttribute("aria-readonly", "true");
    await userEvent.click(button("Open Second note"));
    await screen.findByRole("heading", { name: "Second note" });
    expect(
      screen.queryByRole("button", { name: "Delete Voice note" }),
    ).not.toBeInTheDocument();
  });
});

describe("A recording that starts", () => {
  const snapshot = (
    phase: ipc.LiveCaptureSnapshot["phase"],
    revision: number,
  ): ipc.LiveCaptureSnapshot => ({
    phase,
    session_id: phase === "idle" ? null : 9,
    source: "recorder",
    generation: 1,
    revision,
    error: phase === "error" ? "no microphone" : null,
  });
  const show = () =>
    render(
      <RecorderView
        onSelectMeeting={vi.fn()}
        onSelectStreaming={vi.fn()}
        onOpenSettings={vi.fn()}
        meetingTranscriptionActive={false}
      />,
    );

  it("is opened when it runs, because a failed start removes it", async () => {
    let report: (snapshot: ipc.LiveCaptureSnapshot) => void = () => {};
    vi.mocked(ipc.onLiveCaptureState).mockImplementation(async (handler) => {
      report = handler;
      return () => {};
    });
    show();
    await screen.findByRole("heading", { name: "Voice note" });

    await act(async () => report(snapshot("starting", 5)));
    expect(ipc.openRecorderSession).not.toHaveBeenCalledWith(9);
    await act(async () => report(snapshot("capturing", 6)));
    expect(ipc.openRecorderSession).toHaveBeenCalledWith(9);
  });

  it("does not hide the other recordings after it failed", async () => {
    vi.mocked(ipc.getLiveCaptureSnapshot).mockResolvedValue(
      snapshot("error", 5),
    );
    show();

    expect(
      await screen.findByRole("heading", { name: "Voice note" }),
    ).toBeInTheDocument();
    expect(ipc.openRecorderSession).not.toHaveBeenCalledWith(9);
  });
});

it("shows the clock of a recording that runs since before the view was opened", async () => {
  vi.mocked(ipc.openRecorderSession).mockResolvedValue({
    ...recording,
    status: "recording",
  });
  vi.mocked(ipc.getLiveCaptureSnapshot).mockResolvedValue({
    phase: "capturing",
    session_id: recording.id,
    source: "recorder",
    started_at_ms: Date.now() - 300_000,
    generation: 1,
    revision: 1,
    error: null,
  });

  render(
    <RecorderView
      onSelectMeeting={vi.fn()}
      onSelectStreaming={vi.fn()}
      onOpenSettings={vi.fn()}
      meetingTranscriptionActive={false}
    />,
  );

  await waitFor(() =>
    expect(screen.getByRole("status")).toHaveTextContent(/05:0/),
  );
});
