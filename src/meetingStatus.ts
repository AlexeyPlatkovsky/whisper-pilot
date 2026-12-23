import {
  attention,
  settled,
  UNKNOWN_STATUS,
  working,
  type StatusView,
} from "./status";

/** What happens to a transcription right now; the store does not know it. */
export type MeetingActivity =
  "none" | "transcribing" | "diarizing" | "crafting" | "error" | "no-model";

// Maps, so that a stored "constructor" cannot find an inherited property.
const PERSISTED = new Map<string, StatusView>([
  [
    "no_files",
    { ...settled("No files", "no-files", "no-files"), icon: "info" },
  ],
  ["ready", settled("Ready", "ready", "ready")],
  ["finished", settled("Finished", "finished")],
]);

const ACTIVITY = new Map<MeetingActivity, StatusView>([
  ["transcribing", working("Transcribing", "transcribing", "transcribing")],
  ["diarizing", working("Diarizing", "diarizing", "diarizing")],
  ["crafting", working("Crafting MFU", "crafting-mfu", "crafting")],
  ["error", attention("Error", "error")],
  ["no-model", attention("No model", "no-model", "no-model")],
]);

/** A run in flight, or its failure, says more than the stored status, which is
 * from before the run. */
export function resolveMeetingStatus(
  persisted: string | undefined,
  activity: MeetingActivity = "none",
): StatusView {
  return (
    ACTIVITY.get(activity) ?? PERSISTED.get(persisted ?? "") ?? UNKNOWN_STATUS
  );
}
