import type {
  LiveCaptureSnapshot,
  RecorderSession,
  RecorderSessionSummary,
  RecorderStatus,
} from "./ipc";
import { attention, settled, working, type StatusView } from "./status";

export function filterRecorderSessions(
  sessions: RecorderSessionSummary[],
  search: string,
) {
  const query = search.trim().toLocaleLowerCase();
  return query
    ? sessions.filter((session) =>
        session.title.toLocaleLowerCase().includes(query),
      )
    : sessions;
}

export function resolveRecorderError(
  error: string | null,
  snapshot: LiveCaptureSnapshot | null,
  active: RecorderSession | null,
) {
  const captureError =
    snapshot?.source === "recorder" &&
    snapshot.phase === "error" &&
    snapshot.session_id === active?.id
      ? snapshot.error
      : null;
  return error ?? captureError ?? active?.recovery_reason ?? null;
}

const READY = settled("Ready", "ready");
const RECORDING = working("Recording", "on-air", "error");

const PERSISTED: Record<RecorderStatus, StatusView> = {
  recording: RECORDING,
  finalizing: working("Finalizing", "starting", "unknown", false),
  recoverable: attention("Recoverable", "error"),
  delete_failed: attention("Delete failed", "error"),
  completed: settled("Completed", "finished"),
};

export function persistedRecorderStatus(
  status: RecorderStatus,
  isDraft = false,
): StatusView {
  return isDraft ? READY : PERSISTED[status];
}

export function recorderCaptureStatus(
  snapshot: LiveCaptureSnapshot | null,
): StatusView | null {
  if (snapshot?.source !== "recorder") return null;
  switch (snapshot.phase) {
    case "starting":
      return working("Starting", "starting", "unknown", false);
    case "capturing":
      return RECORDING;
    case "stopping":
      return working("Stopping · Finalizing", "starting", "unknown", false);
    case "error":
      return attention("Error", "error");
    case "idle":
      return null;
  }
}

export function resolveRecorderStatus(
  active: RecorderSession | null,
  snapshot: LiveCaptureSnapshot | null,
  polishing: boolean,
): StatusView {
  if (polishing)
    return working("Prettifying…", "prettifying", "crafting", false);
  if (!active)
    return snapshot ? READY : working("Loading", "unknown", "finished", false);
  const isCaptured = !active.is_draft && snapshot?.session_id === active.id;
  return (
    (isCaptured ? recorderCaptureStatus(snapshot) : null) ??
    persistedRecorderStatus(active.status, active.is_draft)
  );
}
