import { Icon } from "./Icon";
import type { StreamingWindow } from "./ipc";
import { formatDetectedLanguage } from "./meetingUtils";
import { detectedLanguages, sourcesLabel } from "./streamingText";

export function StreamingInfoBar({
  sources,
  windows,
  durationLabel,
}: {
  sources: { mic: boolean; system_audio: boolean } | null;
  windows: StreamingWindow[];
  durationLabel: string;
}) {
  const heard = detectedLanguages(windows).map(formatDetectedLanguage);
  return (
    <div className="wp-info-bar">
      <div className="wp-info-left">
        <span className="wp-info-label">Audio Source:</span>
        <span className="wp-file-chip">
          <Icon name="mic" size={14} />
          {sources ? sourcesLabel(sources) : "No audio source"}
        </span>
      </div>
      <div className="wp-info-right">
        <span className="wp-info-meta">
          <Icon name="globe" size={14} />
          {heard.join(", ") || "Auto-detect"}
        </span>
        <span className="wp-info-meta">{durationLabel}</span>
      </div>
    </div>
  );
}
