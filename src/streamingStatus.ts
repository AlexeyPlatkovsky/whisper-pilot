import {
  attention,
  settled,
  UNKNOWN_STATUS,
  working,
  type StatusView,
} from "./status";

const WIDGET_STATES = {
  ready: settled("Ready", "ready"),
  starting: working("Starting…", "starting", "unknown", false),
  "on-air": working("On Air", "on-air", "error"),
  crafting: working("Crafting MFU", "crafting-mfu", "crafting"),
  "mfu-failed": attention("MFU Failed", "mfu-failed"),
  prettifying: working("Prettifying…", "prettifying", "crafting"),
  "prettify-failed": attention("Prettify Failed", "prettify-failed"),
} satisfies Record<string, StatusView>;

export type StreamingWidgetState = keyof typeof WIDGET_STATES;

export function resolveStreamingWidgetStatus(
  state: StreamingWidgetState,
): StatusView {
  return WIDGET_STATES[state];
}

/** For a session that is neither open nor captured. Launch marks sessions cut
 * off by a crash as stopped, so an "active" one is not a normal state. */
export function resolveStreamingRowStatus(persisted: string): StatusView {
  return persisted === "stopped"
    ? settled("Finished", "finished")
    : UNKNOWN_STATUS;
}
