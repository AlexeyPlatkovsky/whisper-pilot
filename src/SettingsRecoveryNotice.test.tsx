import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as ipc from "./ipc";
import { SettingsRecoveryNotice } from "./SettingsRecoveryNotice";

vi.mock("./ipc", () => ({ getSettings: vi.fn() }));

const SETTINGS: ipc.Settings = {
  theme: "system",
  ui_language: "en",
  active_model_diarization: "none",
  export_file_type: "plain_text",
};

describe("SettingsRecoveryNotice", () => {
  beforeEach(() => vi.mocked(ipc.getSettings).mockReset());

  it("shows where the damaged file is kept until it is dismissed", async () => {
    vi.mocked(ipc.getSettings).mockResolvedValue({
      ...SETTINGS,
      recovery_notice: "The old file is kept as settings.broken-1.json",
    });
    const user = userEvent.setup();
    render(<SettingsRecoveryNotice />);

    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "settings.broken-1.json",
    );
    await user.click(screen.getByRole("button", { name: "OK" }));

    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("stays silent when the settings were readable", async () => {
    vi.mocked(ipc.getSettings).mockResolvedValue(SETTINGS);
    render(<SettingsRecoveryNotice />);

    await waitFor(() => expect(ipc.getSettings).toHaveBeenCalled());
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
});
