import { useEffect, useState } from "react";
import { ConfirmDialog } from "./ConfirmDialog";
import { getSettings } from "./ipc";

/** Tells the user once per launch that a damaged settings file was reset. */
export function SettingsRecoveryNotice() {
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    getSettings()
      .then((settings) => setNotice(settings.recovery_notice ?? null))
      .catch(() => {});
  }, []);

  if (!notice) return null;
  return (
    <ConfirmDialog
      label="Settings were reset"
      title="Settings were reset"
      description={notice}
      confirmLabel="OK"
      destructive={false}
      showCancel={false}
      onCancel={() => setNotice(null)}
      onConfirm={() => setNotice(null)}
    />
  );
}
