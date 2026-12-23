import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SettingsScreen } from "./SettingsScreen";
import * as ipc from "./ipc";

// AiModelsSection and AppearanceSection (section content) talk to the
// Tauri IPC layer; mock it at the boundary so these shell/nav-level tests
// don't depend on their internals (covered by their own test files).
vi.mock("./ipc", () => ({
  listTaskModels: vi.fn(async () => []),
  downloadModel: vi.fn(),
  deleteModel: vi.fn(),
  onModelDownloadProgress: vi.fn(async () => () => {}),
  onModelsChanged: vi.fn(async () => () => {}),
  getSettings: vi.fn(async () => ({
    theme: "system",
    ui_language: "en",
    active_model_diarization: "none",
  })),
  setSetting: vi.fn(),
  getRecorderShortcutStatus: vi.fn(async () => ({
    configured: "Control+Option+Space",
    active: true,
  })),
  setRecorderShortcut: vi.fn(),
  setBubbleAlwaysOnTop: vi.fn(),
}));

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(ipc.listTaskModels).mockResolvedValue([]);
});

describe("SettingsScreen", () => {
  it("selects the AI models section by default", () => {
    render(<SettingsScreen onClose={vi.fn()} />);

    expect(screen.getByRole("tab", { name: "AI models" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });

  it("switches the visible section when a nav item is clicked", async () => {
    const user = userEvent.setup();
    render(<SettingsScreen onClose={vi.fn()} />);

    await user.click(screen.getByRole("tab", { name: "Appearance" }));

    expect(screen.getByRole("tab", { name: "Appearance" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(screen.getByRole("tab", { name: "AI models" })).toHaveAttribute(
      "aria-selected",
      "false",
    );
    expect(
      await screen.findByRole("group", { name: "Theme" }),
    ).toBeInTheDocument();
  });

  it("calls onClose when the close button is clicked", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<SettingsScreen onClose={onClose} />);

    await user.click(screen.getByRole("button", { name: "Close settings" }));

    expect(onClose).toHaveBeenCalledOnce();
  });

  it("calls onClose when Escape is pressed", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<SettingsScreen onClose={onClose} />);

    await user.keyboard("{Escape}");

    expect(onClose).toHaveBeenCalledOnce();
  });

  it("[WP-130] moves focus into Settings, traps Tab, and restores the opener on close", async () => {
    const user = userEvent.setup();
    function Harness() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setOpen(true)}>
            Open settings
          </button>
          {open && <SettingsScreen onClose={() => setOpen(false)} />}
        </>
      );
    }
    render(<Harness />);

    const opener = screen.getByRole("button", { name: "Open settings" });
    await user.click(opener);
    const close = screen.getByRole("button", { name: "Close settings" });
    expect(close).toHaveFocus();

    const dialog = screen.getByRole("dialog", { name: "Settings" });
    const controls = Array.from(
      dialog.querySelectorAll<HTMLElement>(
        "button:not([disabled]), input:not([disabled])",
      ),
    );
    controls.at(-1)?.focus();
    await user.tab();
    expect(document.activeElement).toBe(close);

    await user.click(close);
    expect(opener).toHaveFocus();
  });

  it("Escape in a model-delete confirmation closes only that modal and keeps Settings open", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([
      {
        id: "transcription",
        task: "transcription",
        label: "Whisper large-v3-turbo (Q8)",
        downloaded: true,
        size_bytes: 874_188_075,
        recommended: false,
        engine: "whisper",
        compatible_modes: ["meeting", "streaming", "recorder"],
      },
    ]);
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<SettingsScreen onClose={onClose} />);

    const settings = screen.getByRole("dialog", { name: "Settings" });
    await user.click(
      await screen.findByRole("button", {
        name: /delete whisper large-v3-turbo/i,
      }),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();

    await user.keyboard("{Escape}");

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    expect(settings).toBeInTheDocument();
  });

  it("Escape in a model-download dialog closes only that dialog and keeps Settings open", async () => {
    vi.mocked(ipc.listTaskModels).mockResolvedValue([
      {
        id: "transcription",
        task: "transcription",
        label: "Whisper large-v3-turbo (Q8)",
        downloaded: false,
        size_bytes: 874_188_075,
        recommended: false,
        engine: "whisper",
        compatible_modes: ["meeting", "streaming", "recorder"],
      },
    ]);
    vi.mocked(ipc.downloadModel).mockReturnValue(new Promise(() => {}));
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<SettingsScreen onClose={onClose} />);

    await user.click(
      await screen.findByRole("button", {
        name: /download whisper large-v3-turbo/i,
      }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: /download whisper large-v3-turbo/i,
    });
    const close = within(dialog).getByRole("button", { name: "Close" });
    expect(close).toHaveFocus();

    await user.keyboard("{Tab}");
    expect(close).toHaveFocus();

    await user.keyboard("{Escape}");

    expect(
      screen.queryByRole("dialog", {
        name: /download whisper large-v3-turbo/i,
      }),
    ).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("starts at the close button, also when nothing had the focus, and reaches every section via Tab", async () => {
    const user = userEvent.setup();
    render(<SettingsScreen onClose={vi.fn()} />);

    const closeButton = screen.getByRole("button", { name: "Close settings" });
    const tabs = screen.getAllByRole("tab");

    expect(document.activeElement).toBe(closeButton);
    for (const tab of tabs) {
      await user.tab();
      expect(document.activeElement).toBe(tab);
    }
  });

  it("switches to the App language section", async () => {
    const user = userEvent.setup();
    render(<SettingsScreen onClose={vi.fn()} />);

    await user.click(screen.getByRole("tab", { name: "App language" }));

    expect(screen.getByRole("tab", { name: "App language" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(screen.getByRole("radio", { name: "English" })).toBeInTheDocument();
  });

  it("offers no cloud or network provider section", () => {
    render(<SettingsScreen onClose={vi.fn()} />);

    expect(screen.getAllByRole("tab").map((tab) => tab.textContent)).toEqual([
      "AI models",
      "Appearance",
      "App language",
      "Export",
      "Recorder",
    ]);
  });

  it("renders the Export and Recorder settings sections", async () => {
    const user = userEvent.setup();
    render(<SettingsScreen onClose={vi.fn()} />);

    await user.click(screen.getByRole("tab", { name: "Export" }));
    expect(screen.getByRole("heading", { name: "Export" })).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Recorder" }));
    expect(
      screen.getByRole("heading", { name: "Global recording shortcut" }),
    ).toBeInTheDocument();
  });
});
