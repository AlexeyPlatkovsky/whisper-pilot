import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as ipc from "./ipc";
import type { RecorderSession, StreamingSession } from "./ipc";
import { RecorderView, type RecorderPolishing } from "./RecorderView";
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
  const recorder = (polishing?: RecorderPolishing) => (
    <RecorderView
      onSelectMeeting={vi.fn()}
      onSelectStreaming={vi.fn()}
      onOpenSettings={vi.fn()}
      meetingTranscriptionActive={false}
      polishing={polishing}
    />
  );

  it("is not possible while a continued recording starts", async () => {
    vi.mocked(ipc.getMicrophonePermissionStatus).mockResolvedValue(
      "authorized",
    );
    vi.mocked(ipc.startRecorderSession).mockReturnValue(new Promise(() => {}));
    render(recorder());
    await waitFor(() => expect(button("Prettify transcript")).toBeEnabled());

    await userEvent.click(button("Continue"));

    expect(button("Prettify transcript")).toBeDisabled();
  });

  it("says why it failed when its recording is open again", async () => {
    const setJob = vi.fn();
    render(recorder([{ id: 1, error: "no memory" }, setJob]));

    expect(await screen.findByText(/no memory/)).toBeInTheDocument();
    expect(setJob).toHaveBeenCalledWith(null);
  });

  it("blocks Continue and editing, also after a change of mode", async () => {
    vi.mocked(ipc.generateRecorderPolish).mockReturnValue(
      new Promise(() => {}),
    );
    const view = render(recorder([{ id: 1 }, vi.fn()]));

    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent("Prettifying"),
    );
    expect(button("Continue")).toBeDisabled();
    await userEvent.click(screen.getByText("Hello note"));
    expect(
      screen.getByRole("textbox", { name: "Transcript segment 101" }),
    ).toHaveAttribute("aria-readonly", "true");
    view.unmount();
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
