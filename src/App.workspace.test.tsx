import { mockCreateIpc } from "./test/ipcMock";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { App } from "./App";
import * as ipc from "./ipc";
import {
  TRANSCRIPTION_DOWNLOADED,
  TRANSCRIPTION_NOT_DOWNLOADED,
  EMPTY_MEETING,
  HELLO_SEGMENT,
  transcribedMeeting,
  transcribeResult,
  waitForAddFileEnabled,
  chooseAndTranscribe,
  resetAppMocks,
} from "./test/appTestHarness";

vi.mock("./ipc", () => mockCreateIpc());

beforeEach(resetAppMocks);

describe("App — file handling", () => {
  it("does nothing when the file dialog is cancelled", async () => {
    vi.mocked(ipc.openFileDialog).mockResolvedValue(null);
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await user.click(screen.getByRole("button", { name: "Choose file" }));

    expect(ipc.setMeetingSource).not.toHaveBeenCalled();
    expect(screen.getByText("No file loaded")).toBeInTheDocument();
  });

  it("attaches a chosen file without transcribing until Transcribe is clicked", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await user.click(screen.getByRole("button", { name: "Choose file" }));

    // File is attached, but no transcript is produced on its own.
    expect(await screen.findByText("meeting.mp3")).toBeInTheDocument();
    expect(ipc.transcribeMeeting).not.toHaveBeenCalled();
    expect(screen.queryByText("Hello")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Transcribe" }));
    expect(await screen.findByText("Hello")).toBeInTheDocument();
    expect(ipc.transcribeMeeting).toHaveBeenCalledWith(EMPTY_MEETING.id);
  });

  it("notices a model whose download ended while Settings was closed", async () => {
    let change: (update: ipc.ModelsChanged) => void = () => {};
    vi.mocked(ipc.onModelsChanged).mockImplementationOnce(async (handler) => {
      change = handler;
      return () => {};
    });
    vi.mocked(ipc.listTaskModels).mockResolvedValue([
      TRANSCRIPTION_NOT_DOWNLOADED,
    ]);
    render(<App />);
    const choose = await screen.findByRole("button", { name: "Choose file" });
    await screen.findByText(/The Whisper model isn't downloaded/i);
    expect(choose).toBeDisabled();

    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    act(() => change({ id: "transcription", error: null }));

    await waitFor(() => expect(choose).toBeEnabled());
  });

  it("shows a model-missing warning when the transcription model is not downloaded", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([
      TRANSCRIPTION_NOT_DOWNLOADED,
    ]);
    render(<App />);

    expect(
      await screen.findByText(/The Whisper model isn't downloaded/i),
    ).toBeInTheDocument();
  });

  it("displays the transcription error when transcribeMeeting rejects", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    vi.mocked(ipc.transcribeMeeting).mockRejectedValue(
      new Error("whisper failed"),
    );
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);

    expect(await screen.findByText(/whisper failed/i)).toBeInTheDocument();
  });

  it("shows a blocking modal when transcription succeeds but diarization degraded, dismissed by OK", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    vi.mocked(ipc.transcribeMeeting).mockResolvedValue(
      transcribeResult(
        transcribedMeeting([HELLO_SEGMENT]),
        "active diarization model is missing",
      ),
    );
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);

    const dialog = await screen.findByRole("alertdialog", {
      name: "Speaker identification issue",
    });
    expect(dialog).toHaveTextContent("active diarization model is missing");

    await user.click(screen.getByRole("button", { name: "OK" }));

    expect(
      screen.queryByRole("alertdialog", {
        name: "Speaker identification issue",
      }),
    ).not.toBeInTheDocument();
  });

  it("does not show the diarization warning modal when transcription succeeds cleanly", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);
    await screen.findByText("Hello");

    expect(
      screen.queryByRole("alertdialog", {
        name: "Speaker identification issue",
      }),
    ).not.toBeInTheDocument();
  });

  it("removes the attached file chip and keeps the transcript", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);
    await screen.findByText("Hello");

    vi.mocked(ipc.setMeetingSource).mockResolvedValue({
      ...transcribedMeeting([HELLO_SEGMENT]),
      source_path: undefined,
      source_name: undefined,
    });
    await user.click(screen.getByRole("button", { name: "Remove file" }));

    expect(await screen.findByText("No file loaded")).toBeInTheDocument();
    expect(ipc.setMeetingSource).toHaveBeenCalledWith(EMPTY_MEETING.id, null);
    expect(screen.getByText("Hello")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Transcribe" })).toBeDisabled();
  });

  it("saves the transcript when Save is clicked", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);
    await screen.findByText("Hello");

    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(ipc.saveTextDialog).toHaveBeenCalledWith("Hello", "meeting.txt");
  });

  it("saves as Markdown with a .md extension when that is the persisted export file type", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    vi.mocked(ipc.getSettings).mockResolvedValue({
      theme: "system",
      ui_language: "en",
      active_model_diarization: "none",
      export_file_type: "markdown",
    });
    const user = userEvent.setup();
    render(<App />);

    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);
    await screen.findByText("Hello");

    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(ipc.saveTextDialog).toHaveBeenCalledWith(
      "# New Transcription\n\n[0:00] Hello\n",
      "meeting.md",
    );
  });

  it("makes subtitles from the decoded phrases and not from the merged blocks", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    vi.mocked(ipc.getSettings).mockResolvedValue({
      theme: "system",
      ui_language: "en",
      active_model_diarization: "none",
      export_file_type: "srt",
    });
    vi.mocked(ipc.listTranscriptPhrases).mockResolvedValue([
      { start_ms: 0, end_ms: 400, text: "Hel", speaker_id: 0 },
      { start_ms: 400, end_ms: 1000, text: "lo", speaker_id: 0 },
    ]);
    const user = userEvent.setup();
    render(<App />);
    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);
    await screen.findByText("Hello");

    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(ipc.saveTextDialog).toHaveBeenCalledWith(
      "1\n00:00:00,000 --> 00:00:00,400\nSpeaker 1: Hel\n\n2\n00:00:00,400 --> 00:00:01,000\nlo\n",
      "meeting.srt",
    );
  });

  it("copies the Markdown rendering to the clipboard when that is the persisted export file type", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    vi.mocked(ipc.getSettings).mockResolvedValue({
      theme: "system",
      ui_language: "en",
      active_model_diarization: "none",
      export_file_type: "markdown",
    });
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(<App />);

    await waitForAddFileEnabled();
    await chooseAndTranscribe(user);
    await screen.findByText("Hello");

    await user.click(screen.getByRole("button", { name: "Copy transcript" }));

    expect(writeText).toHaveBeenCalledWith(
      "# New Transcription\n\n[0:00] Hello\n",
    );
  });
});

describe("App — sidebar", () => {
  it("collapses the Meeting workspace to the floating bubble", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    const user = userEvent.setup();
    render(<App />);
    await waitForAddFileEnabled();

    await user.click(
      screen.getByRole("button", { name: "Collapse to floating bubble" }),
    );

    expect(ipc.collapseToBubble).toHaveBeenCalledOnce();
  });

  it("toggles the sidebar when the toggle button is clicked", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    const user = userEvent.setup();
    render(<App />);

    await waitFor(() =>
      expect(
        screen.getByLabelText("Search transcriptions"),
      ).toBeInTheDocument(),
    );

    await user.click(screen.getByRole("button", { name: "Toggle sidebar" }));

    expect(
      screen.queryByLabelText("Search transcriptions"),
    ).not.toBeInTheDocument();
  });

  it("filters meetings by title only after three characters and shows no matches", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    vi.mocked(ipc.listMeetings).mockResolvedValue([
      {
        id: 2,
        title: "Roadmap review",
        created_at_ms: 2_000,
        status: "finished",
      },
      {
        id: 1,
        title: "Weekly sync",
        created_at_ms: 1_000,
        status: "finished",
      },
    ]);
    vi.mocked(ipc.openMeeting).mockResolvedValue({
      ...transcribedMeeting([HELLO_SEGMENT]),
      id: 2,
      title: "Roadmap review",
    });
    const user = userEvent.setup();
    render(<App />);

    const search = await screen.findByLabelText("Search transcriptions");
    const sidebar = search.closest("aside");
    expect(sidebar).not.toBeNull();
    // BVA: filtering starts at exactly three characters and resets at two.
    await user.type(search, "roa");
    expect(within(sidebar!).getByText("Roadmap review")).toBeInTheDocument();
    expect(within(sidebar!).queryByText("Weekly sync")).not.toBeInTheDocument();

    await user.type(search, "x");
    expect(await screen.findByText("No matches")).toBeInTheDocument();

    await user.clear(search);
    await user.type(search, "ro");
    expect(within(sidebar!).getByText("Roadmap review")).toBeInTheDocument();
    expect(within(sidebar!).getByText("Weekly sync")).toBeInTheDocument();
  });
});

describe("App — Streaming mode toggle", () => {
  it("opens the Streaming view from the sidebar toggle and returns to Meetings", async () => {
    const user = userEvent.setup();
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    render(<App />);
    await waitForAddFileEnabled();

    await user.click(screen.getByRole("button", { name: "Meeting" }));

    expect(
      await screen.findByRole("heading", { name: "Meeting" }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Transcription" }));

    expect(
      await screen.findByRole("button", { name: "Choose file" }),
    ).toBeInTheDocument();
  });

  it("moves between Recorder, Streaming, and Meeting while settings stay scoped to the active workspace", async () => {
    const user = userEvent.setup();
    vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
    render(<App />);
    await waitForAddFileEnabled();

    await user.click(screen.getByRole("button", { name: "Recorder" }));
    expect(
      await screen.findByRole("heading", { name: "New recording" }),
    ).toBeInTheDocument();

    const recorderSettings = screen.getByRole("button", { name: "Settings" });
    await waitFor(() => expect(recorderSettings).toBeEnabled());
    await user.click(recorderSettings);
    expect(
      await screen.findByRole("dialog", { name: "Settings" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Close settings" }));

    await user.click(screen.getByRole("button", { name: "Meeting" }));
    expect(
      await screen.findByRole("heading", { name: "Meeting" }),
    ).toBeInTheDocument();
    const streamingSettings = screen.getByRole("button", { name: "Settings" });
    await waitFor(() => expect(streamingSettings).toBeEnabled());
    await user.click(streamingSettings);
    expect(
      await screen.findByRole("dialog", { name: "Settings" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Close settings" }));

    await user.click(screen.getByRole("button", { name: "Recorder" }));
    expect(
      await screen.findByRole("heading", { name: "New recording" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Transcription" }));
    expect(
      await screen.findByRole("button", { name: "Choose file" }),
    ).toBeInTheDocument();
  });
});
