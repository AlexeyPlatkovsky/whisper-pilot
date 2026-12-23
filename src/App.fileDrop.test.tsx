import { mockCreateIpc } from "./test/ipcMock";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import * as ipc from "./ipc";
import type { FileDrag, Meeting } from "./ipc";
import {
  EMPTY_MEETING,
  HELLO_SEGMENT,
  TRANSCRIPTION_DOWNLOADED,
  resetAppMocks,
  transcribedMeeting,
  waitForAddFileEnabled,
} from "./test/appTestHarness";

vi.mock("./ipc", () => mockCreateIpc());

let drag: (event: FileDrag) => void = () => {};
const drop = (...dropped: string[]) =>
  act(() => drag({ isOver: false, dropped }));

async function renderWith(meeting: Meeting) {
  vi.mocked(ipc.listMeetings).mockResolvedValue([meeting]);
  vi.mocked(ipc.openMeeting).mockResolvedValue(meeting);
  render(<App />);
  await waitForAddFileEnabled();
  // A file that comes before the first item is open gets an item of its own.
  await screen.findByRole("button", {
    name: `Open ${meeting.title}`,
    current: "page",
  });
}

beforeEach(() => {
  resetAppMocks();
  vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
  vi.mocked(ipc.onFileDrag).mockImplementation(async (handler) => {
    drag = handler;
    return () => {};
  });
  let nextId = 200;
  vi.mocked(ipc.createMeeting).mockImplementation(async () => ({
    ...EMPTY_MEETING,
    id: nextId++,
  }));
  vi.mocked(ipc.setMeetingSource).mockImplementation(async (id, path) => ({
    ...EMPTY_MEETING,
    id,
    title: path ?? "",
    source_path: path ?? undefined,
  }));
});

describe("App — dropped files", () => {
  it("shows where to drop while files are held over the window", async () => {
    await renderWith(EMPTY_MEETING);

    act(() => drag({ isOver: true, dropped: [] }));
    expect(screen.getByText(/Drop audio or video files/)).toBeInTheDocument();
    act(() => drag({ isOver: false, dropped: [] }));

    expect(screen.queryByText(/Drop audio or video/)).not.toBeInTheDocument();
    expect(ipc.setMeetingSource).not.toHaveBeenCalled();
  });

  it("puts the first file into the open empty transcription and adds one for each other", async () => {
    await renderWith(EMPTY_MEETING);

    drop("/a.mp3", "/notes.txt", "/b.MP4");

    await waitFor(() =>
      expect(vi.mocked(ipc.setMeetingSource).mock.calls).toEqual([
        [EMPTY_MEETING.id, "/a.mp3"],
        [200, "/b.MP4"],
      ]),
    );
    expect(ipc.transcribeMeeting).not.toHaveBeenCalled();
  });

  it("never replaces an existing transcript", async () => {
    await renderWith(transcribedMeeting([HELLO_SEGMENT]));

    drop("/a.mp3");

    await screen.findByRole("heading", { name: "/a.mp3" });
    expect(ipc.setMeetingSource).toHaveBeenCalledExactlyOnceWith(200, "/a.mp3");
  });

  it("says why other files are not taken", async () => {
    await renderWith(EMPTY_MEETING);

    drop("/notes.txt");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Only audio and video files can be transcribed.",
    );
  });

  it("ignores files while a dialog asks about the open item", async () => {
    await renderWith({
      ...transcribedMeeting([HELLO_SEGMENT]),
      source_path: "/old.mp3",
      source_name: "old.mp3",
    });
    await userEvent.click(screen.getByRole("button", { name: "Transcribe" }));
    await screen.findByRole("alertdialog");

    act(() => drag({ isOver: true, dropped: [] }));
    drop("/a.mp3");

    expect(
      screen.queryByText("Drop audio or video files to add them"),
    ).not.toBeInTheDocument();
    expect(ipc.createMeeting).not.toHaveBeenCalled();
  });

  it("ignores files outside Transcription", async () => {
    await renderWith(EMPTY_MEETING);
    await userEvent.click(screen.getByRole("button", { name: "Settings" }));

    drop("/a.mp3");

    expect(ipc.setMeetingSource).not.toHaveBeenCalled();
  });
});
