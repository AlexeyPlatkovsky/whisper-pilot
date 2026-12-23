import { useRef, type Dispatch, type SetStateAction } from "react";
import type { Meeting, MeetingMfu, MeetingSummary, Segment } from "./ipc";
import { MfuPanel } from "./MfuPanel";
import { LibraryHeader } from "./LibraryHeader";
import { LibrarySidebar } from "./LibrarySidebar";
import type { LibraryDialog } from "./LibraryDialogs";
import { FindBar } from "./FindBar";
import { ToggleSwitch } from "./ToggleSwitch";
import { GrowingTextarea } from "./GrowingTextarea";
import { Icon } from "./Icon";
import { ActionIcon } from "./ActionIcon";
import { CopyButton } from "./CopyButton";
import { SpeakerLabelEditor } from "./SpeakerLabelEditor";
import { speakerColorClass } from "./speakerColors";
import { formatClock, formatDuration, formatRange } from "./format";
import { formatDetectedLanguage } from "./meetingUtils";
import { resolveMeetingStatus } from "./meetingStatus";
import type { StatusView } from "./status";
import { t } from "./i18n";

type TranscriptionWorkspaceProps = {
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  onCreate: () => void;
  busy: boolean;
  onOpenSettings: () => void;
  meetingTitle: string;
  activeMeeting: Meeting | null;
  activeIsTranscribing: boolean;
  activeIsDiarizing: boolean;
  isGeneratingMfu: boolean;
  onAsk: (dialog: LibraryDialog) => void;
  headerStatus: StatusView | null;
  transcribingProgress: number | null;
  elapsed: number;
  transcribingPhase: "transcribing" | "diarizing";
  onTranscribe: () => void;
  isStreamingActive: boolean;
  transcriptionModelReady: boolean | null;
  onGenerateMfu: () => Promise<void>;
  hasTranscript: boolean;
  llmModelReady: boolean | null;
  exportText: string;
  status: { kind: "idle" } | { kind: "error"; message: string };
  onStatusError: (message: string) => void;
  onSave: () => void;
  mfu: MeetingMfu | null;
  fileName: string | null;
  canChooseFile: boolean;
  onChooseFile: () => void;
  onRemoveFile: () => void;
  durationLabel: string;
  setIsStreamingOpen: Dispatch<SetStateAction<boolean>>;
  setIsRecorderOpen: Dispatch<SetStateAction<boolean>>;
  meetingSummaries: MeetingSummary[];
  transcribingId: number | null;
  diarizingId: number | null;
  generatingMfuId: number | null;
  onOpenMeeting: (id: number) => void;
  segments: Segment[];
  editingSegmentIndex: number | null;
  setEditingSegmentIndex: Dispatch<SetStateAction<number | null>>;
  resolveSpeakerLabel: (id: number) => string;
  renameSpeaker: (id: number, label: string) => void;
  editSegment: (index: number, value: string) => void;
  diarizationModelReady: boolean | null;
  onDiarize: () => Promise<void>;
  mfuPanelVisible: boolean;
  onToggleMfuPanel: (checked: boolean) => void;
  editMfuField: (field: keyof MeetingMfu, value: string) => void;
};

/**
 * The Transcription workspace is kept separate from the application shell so
 * that navigation/settings lifecycle state does not obscure the editing UI.
 */
export function TranscriptionWorkspace({
  sidebarOpen,
  onToggleSidebar,
  onCreate,
  busy,
  onOpenSettings,
  meetingTitle,
  activeMeeting,
  activeIsTranscribing,
  activeIsDiarizing,
  isGeneratingMfu,
  onAsk,
  headerStatus,
  transcribingProgress,
  elapsed,
  transcribingPhase,
  onTranscribe: handleTranscribe,
  isStreamingActive,
  transcriptionModelReady,
  onGenerateMfu: handleGenerateMfu,
  hasTranscript,
  llmModelReady,
  exportText,
  status,
  onStatusError,
  onSave: handleSave,
  mfu,
  fileName,
  canChooseFile,
  onChooseFile: handleChooseFile,
  onRemoveFile: handleRemoveFile,
  durationLabel,
  setIsStreamingOpen,
  setIsRecorderOpen,
  meetingSummaries,
  transcribingId,
  diarizingId,
  generatingMfuId,
  onOpenMeeting,
  segments,
  editingSegmentIndex,
  setEditingSegmentIndex,
  resolveSpeakerLabel,
  renameSpeaker,
  editSegment,
  diarizationModelReady,
  onDiarize: handleDiarize,
  mfuPanelVisible,
  onToggleMfuPanel: handleToggleMfuPanel,
  editMfuField,
}: TranscriptionWorkspaceProps) {
  const transcriptRef = useRef<HTMLDivElement | null>(null);
  const isLocked = activeIsTranscribing || isGeneratingMfu || activeIsDiarizing;
  const ask = (
    kind: LibraryDialog["kind"],
    item: Pick<Meeting, "id" | "title"> | null = activeMeeting,
  ) => item && onAsk({ kind, id: item.id, title: item.title });
  return (
    <>
      <LibraryHeader
        noun="transcription"
        title={meetingTitle}
        status={headerStatus}
        timer={formatClock(elapsed)}
        progress={activeIsTranscribing ? transcribingProgress : null}
        sidebarOpen={sidebarOpen}
        newDisabled={busy}
        editDisabled={!activeMeeting || isLocked}
        onToggleSidebar={onToggleSidebar}
        onNew={onCreate}
        onOpenSettings={onOpenSettings}
        onRename={() => ask("rename")}
        onDelete={() => ask("delete")}
      >
        <button
          type="button"
          className="wp-icon-btn"
          aria-label="Transcribe"
          title="Transcribe"
          onClick={handleTranscribe}
          disabled={
            busy ||
            isStreamingActive ||
            !activeMeeting?.source_path ||
            activeMeeting?.source_missing ||
            transcriptionModelReady !== true
          }
        >
          <Icon name="captions" size={17} />
        </button>
        <span className="wp-sep" />
        <ActionIcon
          icon="sparkles"
          label="Craft MFU"
          accent
          onClick={() => void handleGenerateMfu()}
          disabled={!hasTranscript || llmModelReady !== true || isLocked}
        />
        <span className="wp-sep" />
        <CopyButton
          text={exportText}
          resetKey={activeMeeting?.id ?? null}
          onError={onStatusError}
          disabled={activeIsTranscribing || !hasTranscript}
        />
        <span className="wp-sep" />
        <button
          type="button"
          className="wp-icon-btn"
          aria-label={t("save")}
          title={t("save")}
          onClick={handleSave}
          disabled={activeIsTranscribing || !hasTranscript}
        >
          <Icon name="download" size={17} />
        </button>
        <span className="wp-sep" />
        <ActionIcon
          icon="eraser"
          label="Clear transcription"
          onClick={() => ask("clear")}
          disabled={!activeMeeting || (!hasTranscript && !mfu) || isLocked}
        />
      </LibraryHeader>

      {/* ---- Meeting info bar ---------------------------------------------- */}
      <div className="wp-info-bar">
        <div className="wp-info-left">
          <span className="wp-info-label">Files:</span>
          <button
            type="button"
            className="wp-icon-btn wp-info-add"
            aria-label="Choose file"
            title="Choose an audio or video file (⌘O)"
            onClick={handleChooseFile}
            disabled={!canChooseFile}
          >
            <Icon name="folder" size={16} />
          </button>
          {fileName ? (
            <span className="wp-file-chip">
              {fileName}
              <button
                type="button"
                className="wp-icon-btn wp-icon-btn--tiny"
                aria-label="Remove file"
                onClick={handleRemoveFile}
                disabled={isLocked}
              >
                <Icon name="x" size={12} />
              </button>
            </span>
          ) : (
            <span className="wp-info-muted">No file loaded</span>
          )}
          {activeMeeting?.source_missing && (
            <span className="wp-info-warning" role="status">
              Source file missing — re-transcribe disabled. The transcript and
              mfu are still readable and editable.
            </span>
          )}
        </div>
        <div className="wp-info-right">
          {activeMeeting?.status === "finished" && (
            <span className="wp-info-meta">
              <Icon name="globe" size={14} />
              {formatDetectedLanguage(activeMeeting.language)}
            </span>
          )}
          <span className="wp-info-meta">{durationLabel}</span>
        </div>
      </div>

      {/* ---- Main content -------------------------------------------------- */}
      <div className="wp-main">
        {sidebarOpen && (
          <LibrarySidebar
            mode="meeting"
            noun="transcription"
            items={meetingSummaries}
            activeId={activeMeeting?.id ?? null}
            durationOf={({ duration_ms }) =>
              duration_ms ? formatDuration(duration_ms) : "—"
            }
            statusOf={({ id, status }) =>
              resolveMeetingStatus(
                status,
                transcribingId === id
                  ? transcribingPhase
                  : diarizingId === id
                    ? "diarizing"
                    : generatingMfuId === id
                      ? "crafting"
                      : "none",
              )
            }
            onOpen={onOpenMeeting}
            onRename={(item) => ask("rename", item)}
            onDelete={(item) => ask("delete", item)}
            onSelectStreaming={() => setIsStreamingOpen(true)}
            onSelectRecorder={() => setIsRecorderOpen(true)}
          />
        )}

        <section className="wp-workspace">
          <div className="wp-transcript-panel">
            <div className="wp-transcript-header">
              <div className="wp-transcript-title-group">
                <h2 className="wp-transcript-title">Transcript</h2>
                <span className="wp-transcript-meta">
                  {hasTranscript
                    ? `${segments.length} segment${segments.length === 1 ? "" : "s"}`
                    : "No segments"}
                </span>
              </div>
              <div className="wp-transcript-actions">
                <Icon name="pencil" size={14} />
                <span>Editable</span>
                <span className="wp-sep" />
                <ActionIcon
                  icon="messages-square"
                  label="Diarize speakers"
                  onClick={() => void handleDiarize()}
                  disabled={
                    !hasTranscript ||
                    activeMeeting?.source_missing ||
                    diarizationModelReady !== true ||
                    busy
                  }
                />
                <span className="wp-sep" />
                <span className="wp-mfu-toggle-label">MFU</span>
                <ToggleSwitch
                  checked={mfuPanelVisible}
                  onChange={handleToggleMfuPanel}
                  label="MFU panel"
                />
              </div>
            </div>
            <div className="wp-separator" />
            <FindBar
              container={transcriptRef}
              itemId={activeMeeting?.id ?? null}
            />
            <div ref={transcriptRef} className="wp-transcript-content">
              {transcriptionModelReady === false && (
                <div className="wp-notice wp-notice--error">
                  {t("modelMissing")}
                </div>
              )}

              {status.kind === "error" && (
                <div className="wp-notice wp-notice--error" role="alert">
                  {status.message}
                </div>
              )}

              {activeIsTranscribing && !hasTranscript && (
                <div className="wp-empty">
                  <p>
                    {transcribingPhase === "diarizing"
                      ? "Diarizing…"
                      : "Transcribing…"}
                  </p>
                </div>
              )}

              {!activeIsTranscribing &&
                !hasTranscript &&
                status.kind !== "error" && (
                  <div className="wp-empty">
                    <p>{t("emptyState")}</p>
                  </div>
                )}

              {hasTranscript &&
                segments.map((seg, i) => {
                  const hasSpeaker = seg.speaker_id !== undefined;
                  return (
                    <div className="wp-speaker-block" key={i}>
                      <span
                        className={`wp-speaker-bar ${hasSpeaker ? speakerColorClass(seg.speaker_id!) : "wp-speaker-bar--none"}`}
                      />
                      <div className="wp-speaker-body">
                        <div className="wp-speaker-head">
                          {hasSpeaker && (
                            <SpeakerLabelEditor
                              speakerId={seg.speaker_id!}
                              label={resolveSpeakerLabel(seg.speaker_id!)}
                              onRename={renameSpeaker}
                              disabled={isLocked}
                            />
                          )}
                          <span className="wp-speaker-time">
                            {formatRange(seg.start_ms, seg.end_ms)}
                          </span>
                        </div>
                        {editingSegmentIndex === i ? (
                          <GrowingTextarea
                            autoFocus
                            className="wp-speaker-text"
                            value={seg.text}
                            aria-label={`Transcript segment ${i + 1}`}
                            onChange={(e) => editSegment(i, e.target.value)}
                            onBlur={() => setEditingSegmentIndex(null)}
                            disabled={isLocked}
                          />
                        ) : (
                          <p
                            className="wp-speaker-text wp-speaker-text--display"
                            role="textbox"
                            aria-label={`Transcript segment ${i + 1}`}
                            aria-readonly="true"
                            tabIndex={0}
                            onClick={() => {
                              const selection = window.getSelection();
                              if (
                                (!selection || selection.isCollapsed) &&
                                !isLocked
                              ) {
                                setEditingSegmentIndex(i);
                              }
                            }}
                            onKeyDown={(event) => {
                              if (event.key === "Enter" && !isLocked) {
                                event.preventDefault();
                                setEditingSegmentIndex(i);
                              }
                            }}
                          >
                            {seg.text}
                          </p>
                        )}
                      </div>
                    </div>
                  );
                })}
            </div>
          </div>

          {/* MFU (summary) panel — hidden by the header switch (WP-96); the
              transcript panel above fills the freed width via its existing
              flex:1 in .wp-transcript-panel. */}
          {mfuPanelVisible && (
            <MfuPanel mfu={mfu} disabled={isLocked} onEdit={editMfuField} />
          )}
        </section>
      </div>
    </>
  );
}
