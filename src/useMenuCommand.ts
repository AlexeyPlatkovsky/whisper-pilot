import { useLayoutEffect, useRef } from "react";
import { onMenuCommand, type MenuCommand } from "./ipc";
import { useIpcListeners } from "./useIpcListeners";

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
        const isCovered = document.querySelector('[aria-modal="true"]');
        if (chosen === command && !isCovered) latest.current?.();
      }),
  ]);
}
