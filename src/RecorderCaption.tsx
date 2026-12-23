import { useRef, useState } from "react";
import {
  getLiveCaptureSnapshot,
  getRecorderShortcutStatus,
  onRecorderError,
  onRecorderPartial,
  onRecorderSegmentCommitted,
  onRecorderSessionChanged,
  openRecorderSession,
  showRecorderWorkspace,
  type RecorderStatus,
} from "./ipc";
import { AppLogo } from "./Icon";
import { useIpcListeners } from "./useIpcListeners";
import { usePartialText } from "./usePartialText";

const STATUS: Record<RecorderStatus, string> = {
  recording: "Listening",
  finalizing: "Finalizing",
  completed: "Completed",
  recoverable: "Recovery required",
  delete_failed: "Cleanup failed",
};

export function RecorderCaption() {
  const [status, setStatus] = useState("Listening");
  const [committed, setCommitted] = useState("");
  const { partial, showPartial, clearPartial } = usePartialText();
  const [shortcut, setShortcut] = useState("Control+Option+Space");
  const sessionId = useRef<number | null>(null);

  const showMessage = (nextStatus: string, message: unknown) => {
    setStatus(nextStatus);
    clearPartial();
    showPartial(String(message));
  };
  const showFailure = (reason: unknown) =>
    showMessage("Recorder error", reason);

  async function refreshShortcut() {
    try {
      const { configured, error } = await getRecorderShortcutStatus();
      setShortcut(configured);
      return error;
    } catch (reason) {
      showMessage("Shortcut status unavailable", reason);
      return null;
    }
  }

  useIpcListeners(
    () => [
      () =>
        onRecorderSessionChanged((session) => {
          if (
            session.status === "recording" &&
            sessionId.current !== session.id
          ) {
            sessionId.current = session.id;
            setCommitted("");
            clearPartial();
            void refreshShortcut();
          }
          if (sessionId.current === session.id)
            setStatus(STATUS[session.status]);
        }),
      () =>
        onRecorderSegmentCommitted((segment) => {
          if (segment.session_id !== sessionId.current) return;
          setCommitted(segment.text);
          clearPartial();
        }),
      () =>
        onRecorderPartial(({ session_id, text }) => {
          if (session_id === sessionId.current) showPartial(text);
        }),
      () =>
        onRecorderError(({ session_id, message }) => {
          if (session_id === undefined || session_id === sessionId.current)
            showFailure(message);
        }),
    ],
    showFailure,
    async () => {
      const [capture, shortcutError] = await Promise.all([
        getLiveCaptureSnapshot(),
        refreshShortcut(),
      ]);
      if (shortcutError) showMessage("Shortcut disabled", shortcutError);
      if (capture.source !== "recorder" || capture.session_id === null) return;
      const session = await openRecorderSession(capture.session_id);
      sessionId.current = session.id;
      setStatus(STATUS[session.status]);
      setCommitted(session.segments.at(-1)?.text ?? "");
      clearPartial();
    },
  );

  return (
    <main
      className="recorder-caption"
      aria-label="Open Recorder workspace"
      aria-live="polite"
      role="button"
      tabIndex={0}
      onClick={() => void showRecorderWorkspace().catch(showFailure)}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          event.currentTarget.click();
        }
      }}
    >
      <div className="recorder-caption__status">
        <AppLogo size={24} />
        <strong>{status}</strong>
        <span>{shortcut.replaceAll("+", " ")}</span>
      </div>
      <p>
        {committed && <span>{committed} </span>}
        {partial.stable && <span>{partial.stable} </span>}
        {partial.unstable && <em>{partial.unstable}</em>}
        {!committed && !partial.stable && !partial.unstable && (
          <em>Start speaking…</em>
        )}
      </p>
    </main>
  );
}
