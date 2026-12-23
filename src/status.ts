import type { IconName } from "./Icon";
import type { StatusColorKey } from "./statusColors";

export type StatusTone =
  | "no-files"
  | "ready"
  | "transcribing"
  | "diarizing"
  | "crafting"
  | "finished"
  | "error"
  | "no-model"
  | "unknown";

/** How a state looks in the header and on its row in the library. One table of
 * each mode feeds both, so they cannot describe an item differently. */
export interface StatusView {
  /** The `wp-tone--*` class. */
  tone: StatusTone;
  /** The `wp-status--*` class: the color chosen in Settings wins over the tone. */
  statusKey: StatusColorKey;
  label: string;
  icon: IconName;
  /** Work is under way. */
  spinning: boolean;
  showTimer: boolean;
}

const AT_REST = { spinning: false, showTimer: false };

export function settled(
  label: string,
  statusKey: StatusColorKey,
  tone: StatusTone = "finished",
): StatusView {
  return { label, statusKey, tone, icon: "check", ...AT_REST };
}

export function attention(
  label: string,
  statusKey: StatusColorKey,
  tone: StatusTone = "error",
): StatusView {
  return { label, statusKey, tone, icon: "alert-circle", ...AT_REST };
}

export function working(
  label: string,
  statusKey: StatusColorKey,
  tone: StatusTone,
  showTimer = true,
): StatusView {
  const icon = "refresh-cw";
  return { label, statusKey, tone, icon, spinning: true, showTimer };
}

/** A stored value that this version does not know. */
export const UNKNOWN_STATUS = attention("Unknown", "unknown", "unknown");
