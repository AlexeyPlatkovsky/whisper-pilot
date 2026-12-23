import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MeetingDialogs } from "./MeetingDialogs";

describe("rename dialog", () => {
  it("keeps Tab focus inside while it is modal", async () => {
    const user = userEvent.setup();
    render(
      <>
        <button type="button">Behind the dialog</button>
        <MeetingDialogs
          renameTarget={{ id: 1, title: "Weekly" }}
          renameDraft="Weekly"
          renameError={null}
          onRenameDraftChange={vi.fn()}
          onRename={vi.fn()}
          onCloseRename={vi.fn()}
          deleteTarget={null}
          onDeleteCancel={vi.fn()}
          onDelete={vi.fn(async () => {})}
          replacePending={null}
          onReplaceCancel={vi.fn()}
          onReplace={vi.fn()}
          clearPending={false}
          activeMeeting={null}
          onClearCancel={vi.fn()}
          onClear={vi.fn(async () => {})}
          diarizationWarning={null}
          onDismissDiarizationWarning={vi.fn()}
        />
      </>,
    );
    const input = screen.getByRole("textbox", { name: "Transcription title" });
    const save = screen.getByRole("button", { name: "Save" });

    save.focus();
    await user.tab();
    expect(input).toHaveFocus();

    await user.tab({ shift: true });
    expect(save).toHaveFocus();
  });
});
