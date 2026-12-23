import { listen } from "@tauri-apps/api/event";

/** The app's own commands in the menu bar; see `commands/menu.rs`. */
export type MenuCommand = "new" | "open" | "settings" | "find";

export const onMenuCommand = (handler: (command: MenuCommand) => void) =>
  listen<MenuCommand>("menu_command", (event) => handler(event.payload));
