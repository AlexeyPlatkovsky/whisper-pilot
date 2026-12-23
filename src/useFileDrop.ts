import { useEffect, useRef, useState } from "react";
import { MEDIA_EXTENSIONS, onFileDrag } from "./ipc";
import { useIpcListeners } from "./useIpcListeners";

function isMedia(path: string) {
  const extension = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
  return MEDIA_EXTENSIONS.includes(extension);
}

/** Takes the audio and video files dropped on the window while `isEnabled`.
 * Returns whether files are being held over it. */
export function useFileDrop(
  isEnabled: boolean,
  onFiles: (paths: string[]) => void,
  onError: (message: string) => void,
): boolean {
  const [isOver, setIsOver] = useState(false);
  const latest = useRef({ isEnabled, onFiles, onError });
  useEffect(() => {
    latest.current = { isEnabled, onFiles, onError };
  });

  useIpcListeners(() => [
    () =>
      onFileDrag((drag) => {
        setIsOver(drag.isOver);
        const { isEnabled, onFiles, onError } = latest.current;
        if (!isEnabled || drag.dropped.length === 0) return;
        const media = drag.dropped.filter(isMedia);
        if (media.length > 0) onFiles(media);
        else onError("Only audio and video files can be transcribed.");
      }),
  ]);
  return isEnabled && isOver;
}
