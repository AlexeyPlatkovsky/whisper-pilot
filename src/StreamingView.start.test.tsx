import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import * as ipc from "./ipc";
import { StreamingView } from "./StreamingView";

vi.mock("./ipc", async () => (await import("./test/ipcMock")).mockCreateIpc());

/** Rust creates the meeting first and can fail afterwards. */
function failStartWith(message: string) {
  vi.mocked(ipc.startStreamingSession).mockImplementation(async () => {
    vi.mocked(ipc.listStreamingSessions).mockResolvedValue([
      {
        id: 7,
        title: "New Meeting",
        created_at_ms: 1,
        updated_at_ms: 1,
        status: "stopped",
        translation_enabled: false,
      },
    ]);
    throw message;
  });
}

beforeEach(async () => {
  vi.clearAllMocks();
  vi.mocked(ipc.listStreamingSessions).mockResolvedValue([]);
  render(<StreamingView onClose={vi.fn()} onOpenSettings={vi.fn()} />);
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Start" })).toBeEnabled(),
  );
});

it("lists the meeting of a start that failed and says why", async () => {
  failStartWith("speech model not found");

  await userEvent.click(screen.getByRole("button", { name: "Start" }));

  expect(await screen.findByRole("alert")).toHaveTextContent(
    "speech model not found",
  );
  expect(
    await screen.findByRole("button", { name: "Open New Meeting" }),
  ).toBeInTheDocument();
});

it("shows no error when the user stops a start", async () => {
  failStartWith("audio capture failed: the start was cancelled");

  await userEvent.click(screen.getByRole("button", { name: "Start" }));

  await screen.findByRole("button", { name: "Open New Meeting" });
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});
