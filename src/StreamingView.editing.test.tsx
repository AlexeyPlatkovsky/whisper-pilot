import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as ipc from "./ipc";
import type { StreamingSession } from "./ipc";
import { StreamingView } from "./StreamingView";

vi.mock("./ipc", async () => (await import("./test/ipcMock")).mockCreateIpc());

const MFU = {
  summary: "Roadmap",
  decisions: "",
  action_items: "",
  open_questions: "",
  participants: "",
  outdated: false,
};

function meeting(extra: Partial<StreamingSession> = {}): StreamingSession {
  return {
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
        text: "Helo team",
        language: "en",
        outcome_ok: true,
      },
    ],
    mfu: MFU,
    ...extra,
  };
}

async function show(opened: StreamingSession) {
  const { windows: _windows, mfu: _mfu, ...summary } = opened;
  vi.mocked(ipc.listStreamingSessions).mockResolvedValue([summary]);
  vi.mocked(ipc.openStreamingSession).mockResolvedValue(opened);
  render(<StreamingView onClose={vi.fn()} onOpenSettings={vi.fn()} />);
  await screen.findByRole("heading", { name: "Standup" });
}

const phrase = () => screen.getByRole("textbox", { name: /Phrase at 0:00/ });

async function retype(element: HTMLElement, text: string) {
  const user = userEvent.setup();
  await user.click(element);
  await user.clear(element);
  await user.type(element, text);
  await user.tab();
}

describe("StreamingView editing", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(ipc.updateStreamingWindow).mockResolvedValue();
    vi.mocked(ipc.updateStreamingMfu).mockResolvedValue();
  });

  it("saves a corrected phrase and uses it from then on", async () => {
    await show(meeting());
    expect(screen.getByText("Editable")).toBeInTheDocument();

    await retype(phrase(), "Hello team");

    expect(phrase()).toHaveTextContent("Hello team");
    await waitFor(() =>
      expect(ipc.updateStreamingWindow).toHaveBeenCalledExactlyOnceWith(
        1,
        0,
        "Hello team",
      ),
    );
  });

  it("saves the phrase that is being typed when New comes from the menu", async () => {
    const listeners = new Set<(command: ipc.MenuCommand) => void>();
    vi.mocked(ipc.onMenuCommand).mockImplementation(async (handler) => {
      listeners.add(handler);
      return () => listeners.delete(handler);
    });
    const { windows: _windows, mfu: _mfu, ...summary } = meeting();
    vi.mocked(ipc.createStreamingSession).mockResolvedValue({
      ...summary,
      id: 2,
      title: "New Meeting",
    });
    await show(meeting());
    await userEvent.type(phrase(), "!");

    // A shortcut of the menu bar takes no focus from the phrase.
    act(() => listeners.forEach((choose) => choose("new")));

    await screen.findByRole("heading", { name: "New Meeting" });
    expect(ipc.updateStreamingWindow).toHaveBeenCalledExactlyOnceWith(
      1,
      0,
      expect.stringContaining("!"),
    );
  });

  it("saves after a pause in typing, before the phrase is left", async () => {
    await show(meeting());

    await userEvent.type(phrase(), "!");

    await waitFor(
      () => expect(ipc.updateStreamingWindow).toHaveBeenCalledOnce(),
      { timeout: 3_000 },
    );
    expect(phrase()).toHaveFocus();
  });

  it("ends editing with Enter and keeps the phrase on one line", async () => {
    await show(meeting());
    const user = userEvent.setup();
    await user.click(phrase());
    await user.clear(phrase());

    await user.keyboard("Hello team.{Enter}Next");

    expect(phrase()).toHaveAttribute("aria-readonly", "true");
    expect(phrase()).toHaveTextContent(/^Hello team\.$/);
  });

  it("puts the stored phrase back when it cannot be saved", async () => {
    vi.mocked(ipc.updateStreamingWindow).mockRejectedValue(
      new Error("disk full"),
    );
    await show(meeting());

    await retype(phrase(), "Hello team");

    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(phrase()).toHaveTextContent("Helo team");
  });

  it("saves an edited MFU before crafting reads the meeting", async () => {
    vi.mocked(ipc.generateStreamingMfu).mockResolvedValue(meeting());
    await show(meeting());
    const user = userEvent.setup();

    await user.type(screen.getByRole("textbox", { name: "Decisions" }), "Ship");
    await user.click(screen.getByRole("button", { name: "Craft MFU" }));

    await waitFor(() => expect(ipc.generateStreamingMfu).toHaveBeenCalled());
    expect(ipc.updateStreamingMfu).toHaveBeenCalledExactlyOnceWith(1, {
      ...MFU,
      decisions: "Ship",
    });
    expect(
      vi.mocked(ipc.updateStreamingMfu).mock.invocationCallOrder[0],
    ).toBeLessThan(
      vi.mocked(ipc.generateStreamingMfu).mock.invocationCallOrder[0],
    );
  });

  it("does not offer editing of a live meeting", async () => {
    vi.mocked(ipc.getLiveCaptureSnapshot).mockResolvedValueOnce({
      phase: "capturing",
      session_id: 1,
      source: "streaming",
      generation: 1,
      revision: 1,
      error: null,
    });
    await show(meeting({ status: "active" }));

    await userEvent.click(await screen.findByText("Helo team"));

    expect(phrase()).toHaveAttribute("aria-readonly", "true");
    expect(screen.queryByText("Editable")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Summary" })).toBeDisabled();
  });
});
