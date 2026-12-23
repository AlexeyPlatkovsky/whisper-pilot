import { useLayoutEffect, useRef } from "react";
import { onMenuCommand, type MenuCommand } from "./ipc";
import { useIpcListeners } from "./useIpcListeners";

/** Whether Settings or a dialog lies on top of the workspace. */
export function isWorkspaceCovered() {
  return document.querySelector('[aria-modal="true"]') !== null;
}

/** Runs `handler` when the user chooses `command` in the menu bar or presses its
 * shortcut. Null while it is not possible. Settings or a dialog on top blocks
 * all commands. */
export function useMenuCommand(
  command: MenuCommand,
  handler: (() => void) | null,
) {
  const latest = useRef(handler);
  useLayoutEffect(() => {
    latest.current = handler;
  });
  useIpcListeners(() => [
    () =>
      onMenuCommand((chosen) => {
        if (chosen === command && !isWorkspaceCovered()) latest.current?.();
      }),
  ]);
}
