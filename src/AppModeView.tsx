import type { Dispatch, SetStateAction } from "react";
import type { ExportFileType } from "./export";
import { RecorderView } from "./RecorderView";
import { SettingsLayer } from "./SettingsLayer";
import { StreamingView } from "./StreamingView";

/** Owns mutually exclusive top-level workspace modes; App retains their state. */
export function AppModeView({
  mode,
  exportFileType,
  settingsOpen,
  meetingTranscriptionActive,
  recorderStartPending,
  onRecorderStartPendingChange,
  onSelectMeeting,
  onCloseStreaming,
  onSelectStreaming,
  onSelectRecorder,
  onOpenSettings,
  onCloseSettings,
}: {
  mode: "recorder" | "streaming" | "settings";
  exportFileType: ExportFileType;
  settingsOpen: boolean;
  meetingTranscriptionActive: boolean;
  recorderStartPending: boolean;
  onRecorderStartPendingChange: Dispatch<SetStateAction<boolean>>;
  onSelectMeeting: () => void;
  onCloseStreaming: () => void;
  onSelectStreaming: () => void;
  onSelectRecorder: () => void;
  onOpenSettings: () => void;
  onCloseSettings: () => void;
}) {
  if (mode === "recorder") {
    return (
      <>
        <RecorderView
          exportFileType={exportFileType}
          onSelectMeeting={onSelectMeeting}
          onSelectStreaming={onSelectStreaming}
          onOpenSettings={onOpenSettings}
          meetingTranscriptionActive={meetingTranscriptionActive}
          recorderStartPending={recorderStartPending}
          onRecorderStartPendingChange={onRecorderStartPendingChange}
        />
        <SettingsLayer open={settingsOpen} overlay onClose={onCloseSettings} />
      </>
    );
  }
  if (mode === "streaming") {
    return (
      <>
        <StreamingView
          exportFileType={exportFileType}
          settingsOpen={settingsOpen}
          onClose={onCloseStreaming}
          onOpenSettings={onOpenSettings}
          meetingTranscriptionActive={meetingTranscriptionActive}
          onSelectRecorder={onSelectRecorder}
        />
        <SettingsLayer open={settingsOpen} overlay onClose={onCloseSettings} />
      </>
    );
  }
  return (
    <div className="app">
      <SettingsLayer open={settingsOpen} onClose={onCloseSettings} />
    </div>
  );
}
