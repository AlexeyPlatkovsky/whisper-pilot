import { mockCreateIpc } from "./test/ipcMock";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { App } from "./App";
import * as ipc from "./ipc";
import {
  EMPTY_MEETING,
  TRANSCRIPTION_DOWNLOADED,
  resetAppMocks,
  waitForAddFileEnabled,
} from "./test/appTestHarness";

vi.mock("./ipc", () => mockCreateIpc());

let listeners: Set<(command: ipc.MenuCommand) => void>;

beforeEach(() => {
  resetAppMocks();
  vi.mocked(ipc.listTaskModels).mockResolvedValue([TRANSCRIPTION_DOWNLOADED]);
  listeners = new Set();
  vi.mocked(ipc.onMenuCommand).mockImplementation(async (handler) => {
    listeners.add(handler);
    return () => listeners.delete(handler);
  });
});

async function choose(command: ipc.MenuCommand) {
  await act(async () => {
    for (const listener of [...listeners]) listener(command);
  });
}

it("creates a transcription from the menu", async () => {
  render(<App />);
  await waitForAddFileEnabled();
  vi.mocked(ipc.createMeeting).mockClear();

  await choose("new");

  expect(ipc.createMeeting).toHaveBeenCalledOnce();
});

it("asks for a file from the menu, also when another mode is open", async () => {
  const user = userEvent.setup();
  render(<App />);
  await waitForAddFileEnabled();
  await user.click(screen.getByRole("button", { name: /^Recorder/ }));

  await choose("open");

  expect(ipc.openFileDialog).toHaveBeenCalledOnce();
  expect(
    await screen.findByRole("button", { name: "Choose file" }),
  ).toBeInTheDocument();
});

it("opens Settings from the menu and does nothing else on top of them", async () => {
  render(<App />);
  await waitForAddFileEnabled();
  vi.mocked(ipc.createMeeting).mockClear();

  await choose("settings");
  await screen.findByRole("dialog", { name: "Settings" });
  await choose("new");
  await choose("open");

  expect(ipc.createMeeting).not.toHaveBeenCalled();
  expect(ipc.openFileDialog).not.toHaveBeenCalled();
});

it("keeps menu commands away from an open question", async () => {
  const user = userEvent.setup();
  render(<App />);
  await waitForAddFileEnabled();
  vi.mocked(ipc.createMeeting).mockClear();
  await user.click(
    screen.getByRole("button", { name: `Delete ${EMPTY_MEETING.title}` }),
  );

  await choose("new");

  expect(ipc.createMeeting).not.toHaveBeenCalled();
  expect(screen.getByRole("alertdialog")).toBeInTheDocument();
});
