import { useState } from "react";
import {
  getLiveCaptureSnapshot,
  onLiveCaptureState,
  type LiveCaptureSnapshot,
} from "./ipc";
import { reconcileLiveCaptureSnapshot } from "./liveCaptureState";
import { useIpcListeners } from "./useIpcListeners";

/** The capture that this process runs, whichever mode started it; null until it
 * is known. A failed query does not turn that into "idle". */
export function useLiveCapture(
  onFailure?: (reason: unknown) => void,
): LiveCaptureSnapshot | null {
  const [capture, setCapture] = useState<LiveCaptureSnapshot | null>(null);
  // Subscribing first and ordering by revision leaves no gap before the query.
  const receive = (next: LiveCaptureSnapshot) =>
    setCapture((current) => reconcileLiveCaptureSnapshot(current, next));
  useIpcListeners(
    () => [() => onLiveCaptureState(receive)],
    onFailure,
    async () => receive(await getLiveCaptureSnapshot()),
  );
  return capture;
}
