import { useCallback, useEffect, useState } from "react";
import { getSettings, setSetting } from "./ipc";

/** View preferences are best-effort and never block capture. */
export function useStreamingPreferences() {
  const [mfuPanelVisible, setMfuPanelVisible] = useState(true);

  useEffect(() => {
    getSettings()
      .then((settings) =>
        setMfuPanelVisible(settings.mfu_panel_streaming ?? true),
      )
      .catch(() => setMfuPanelVisible(true));
  }, []);

  const handleToggleMfuPanel = useCallback((next: boolean) => {
    setMfuPanelVisible(next);
    void (async () => {
      try {
        await setSetting("mfu_panel_streaming", next ? "true" : "false");
      } catch {
        // Persistence is best-effort; the visible preference already changed.
      }
    })();
  }, []);

  return {
    mfuPanelVisible,
    handleToggleMfuPanel,
  };
}
