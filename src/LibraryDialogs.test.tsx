import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ComponentProps } from "react";
import { describe, expect, it, vi } from "vitest";
import { LibraryDialogs, type LibraryDialog } from "./LibraryDialogs";

function show(
  kind: LibraryDialog["kind"],
  props: Partial<ComponentProps<typeof LibraryDialogs>> = {},
) {
  const handlers = {
    onClose: vi.fn(),
    onRename: vi.fn(async () => {}),
    onDelete: vi.fn(async () => {}),
    onClear: vi.fn(async () => {}),
    ...props,
  };
  render(
    <LibraryDialogs
      dialog={{ kind, id: 7, title: "Weekly" }}
      noun="recording"
      deleteWarning="Gone for good."
      clearWarning="Only the row stays."
      {...handlers}
    />,
  );
  return handlers;
}

const titleField = () =>
  screen.getByRole("textbox", { name: "Recording title" });

describe("LibraryDialogs", () => {
  it("keeps Tab focus inside the rename dialog while it is modal", async () => {
    const user = userEvent.setup();
    show("rename");
    const save = screen.getByRole("button", { name: "Save" });

    save.focus();
    await user.tab();
    expect(titleField()).toHaveFocus();

    await user.tab({ shift: true });
    expect(save).toHaveFocus();
  });

  it("closes the rename dialog with Escape without saving", async () => {
    const { onClose, onRename } = show("rename");

    await userEvent.keyboard("{Escape}");

    expect(onClose).toHaveBeenCalledOnce();
    expect(onRename).not.toHaveBeenCalled();
  });

  it("saves a trimmed title and closes", async () => {
    const { onClose, onRename } = show("rename");

    await userEvent.clear(titleField());
    await userEvent.type(titleField(), " Daily {Enter}");

    expect(onRename).toHaveBeenCalledExactlyOnceWith(7, "Daily");
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("explains a title that cannot be saved, or was not", async () => {
    const onRename = vi.fn().mockRejectedValue(new Error("disk full"));
    const { onClose } = show("rename", { onRename });

    await userEvent.clear(titleField());
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Recording title is required",
    );
    await userEvent.type(titleField(), "Daily{Enter}");

    expect(await screen.findByText("Error: disk full")).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("stays open when deleting fails, so that it can be tried again", async () => {
    const onDelete = vi.fn().mockRejectedValueOnce(new Error("busy"));
    onDelete.mockResolvedValue(undefined);
    const { onClose } = show("delete", { onDelete });
    const confirm = screen.getByRole("button", { name: "Delete" });

    await userEvent.click(confirm);
    expect(onClose).not.toHaveBeenCalled();
    await userEvent.click(confirm);

    expect(onDelete).toHaveBeenLastCalledWith(7);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("clears the item it was opened for", async () => {
    const { onClear } = show("clear");
    expect(screen.getByText("Only the row stays.")).toBeInTheDocument();

    await userEvent.click(
      screen.getByRole("button", { name: "Clear recording" }),
    );

    expect(onClear).toHaveBeenCalledExactlyOnceWith(7);
  });
});
