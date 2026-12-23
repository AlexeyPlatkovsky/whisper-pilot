import { mockCreateIpc } from "./test/ipcMock";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import * as ipc from "./ipc";
import {
  EMPTY_MEETING,
  resetAppMocks,
  transcribedMeeting,
} from "./test/appTestHarness";
import { toSummary } from "./meetingUtils";

vi.mock("./ipc", () => mockCreateIpc());

const FIRST = {
  ...transcribedMeeting([
    { start_ms: 0, end_ms: 1000, text: "The budget is fine." },
    { start_ms: 1000, end_ms: 2000, text: "Send the budget to Anna." },
  ]),
  id: 1,
  title: "Monday",
};
const SECOND = {
  ...transcribedMeeting([
    { start_ms: 0, end_ms: 1000, text: "Lunch is at noon." },
  ]),
  id: 2,
  title: "Budget lunch",
};
const EMPTY = { ...EMPTY_MEETING, id: 3, title: "Empty" };

const highlighted = (name: string) =>
  [...(CSS.highlights.get(name) ?? [])].map(String);

beforeEach(() => {
  resetAppMocks();
  vi.stubGlobal("CSS", { ...globalThis.CSS, highlights: new Map() });
  vi.stubGlobal(
    "Highlight",
    class extends Set<Range> {
      constructor(...ranges: Range[]) {
        super(ranges);
      }
    },
  );
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  const items = [FIRST, SECOND, EMPTY];
  vi.mocked(ipc.listMeetings).mockResolvedValue(items.map(toSummary));
  vi.mocked(ipc.openMeeting).mockImplementation(async (id) =>
    items.find((item) => item.id === id)!,
  );
});
afterEach(() => vi.unstubAllGlobals());

async function openApp() {
  const listeners: ((command: ipc.MenuCommand) => void)[] = [];
  vi.mocked(ipc.onMenuCommand).mockImplementation(async (handler) => {
    listeners.push(handler);
    return () => {};
  });
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText("The budget is fine.");
  const find = () =>
    act(async () => listeners.forEach((listener) => listener("find")));
  return { user, find };
}

describe("find in the transcript", () => {
  it("highlights the matches and walks through them", async () => {
    const { user, find } = await openApp();
    await find();
    await user.type(
      screen.getByRole("textbox", { name: "Find in transcript" }),
      "budget",
    );

    expect(screen.getByText("1 of 2")).toBeInTheDocument();
    expect(highlighted("wp-find")).toEqual(["budget", "budget"]);
    expect(highlighted("wp-find-current")).toEqual(["budget"]);
    await user.keyboard("{Enter}");
    expect(screen.getByText("2 of 2")).toBeInTheDocument();
    await user.keyboard("{Enter}");
    expect(screen.getByText("1 of 2")).toBeInTheDocument();
    await user.keyboard("{Shift>}{Enter}{/Shift}");
    expect(screen.getByText("2 of 2")).toBeInTheDocument();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("search")).not.toBeInTheDocument();
    expect(highlighted("wp-find")).toEqual([]);
  });

  it("follows the text when another item is opened", async () => {
    const { user, find } = await openApp();
    await find();
    await user.keyboard("lunch");
    expect(screen.getByText("No matches")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Open Budget lunch" }));

    expect(await screen.findByText("1 of 1")).toBeInTheDocument();
  });
});

describe("search in the library", () => {
  it("finds items by title and by text, and shows the text", async () => {
    vi.mocked(ipc.searchLibrary).mockResolvedValue([FIRST.id]);
    const { user } = await openApp();
    await user.click(screen.getByRole("button", { name: "Open Budget lunch" }));
    await screen.findByText("Lunch is at noon.");

    await user.type(screen.getByRole("searchbox"), "budget");

    const monday = await screen.findByRole("button", { name: "Open Monday" });
    expect(ipc.searchLibrary).toHaveBeenCalledExactlyOnceWith(
      "meeting",
      "budget",
    );
    expect(
      screen.getByRole("button", { name: "Open Budget lunch" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Open Empty" }),
    ).not.toBeInTheDocument();

    await user.click(monday);
    expect(await screen.findByText("1 of 2")).toBeInTheDocument();
    expect(
      screen.getByRole("textbox", { name: "Find in transcript" }),
    ).toHaveValue("budget");
  });

  it("does not search texts for one or two letters", async () => {
    const { user } = await openApp();

    await user.type(screen.getByRole("searchbox"), "bu");
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: "Open Monday" }),
      ).not.toBeInTheDocument(),
    );
    await new Promise((resolve) => setTimeout(resolve, 300));

    expect(ipc.searchLibrary).not.toHaveBeenCalled();
  });
});
