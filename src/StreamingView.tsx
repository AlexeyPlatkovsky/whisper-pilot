import { useMemo, useRef, useState, type RefObject } from "react";
import { ActionIcon } from "./ActionIcon";
import { CopyButton } from "./CopyButton";
import {
  copyContent,
  meetingText,
  saveExport,
  type ExportFileType,
} from "./export";
import { formatElapsedClock } from "./format";
import { LibraryDialogs, type LibraryDialog } from "./LibraryDialogs";
import { LibraryHeader } from "./LibraryHeader";
import { LibrarySidebar } from "./LibrarySidebar";
import { MfuPanel } from "./MfuPanel";
import { groupWindowsIntoParagraphs } from "./paragraphs";
import { StreamingInfoBar } from "./StreamingInfoBar";
import { streamingWidgetStatus } from "./streamingScreen";
import {
  resolveStreamingRowStatus,
  resolveStreamingWidgetStatus,
} from "./streamingStatus";
import { formatClockTime, plainTranscript } from "./streamingText";
import { StreamingTranscriptPanel } from "./StreamingTranscriptPanel";
import { useElapsedSeconds } from "./useElapsedSeconds";
import { useFollowTail } from "./useFollowTail";
import { useStreamingPreferences } from "./useStreamingPreferences";
import {
  useStreamingScreen,
  NO_JOBS,
  type StreamingJobs,
} from "./useStreamingScreen";

const MFU_OUTDATED =
  "The meeting continued after this MFU. Craft it again to include the new part.";

export function StreamingView({
  onClose,
  onOpenSettings,
  onSelectRecorder,
  meetingTranscriptionActive = false,
  settingsOpen = false,
  exportFileType = "plain_text",
  jobsRef,
}: {
  jobsRef?: RefObject<StreamingJobs>;
  exportFileType?: ExportFileType;
  settingsOpen?: boolean;
  onClose: () => void;
  onOpenSettings: () => void;
  onSelectRecorder?: () => void;
  meetingTranscriptionActive?: boolean;
}) {
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const { mfuPanelVisible, handleToggleMfuPanel } = useStreamingPreferences();
  const [dialog, setDialog] = useState<LibraryDialog | null>(null);

  const ownJobsRef = useRef(NO_JOBS);
  const screen = useStreamingScreen({
    settingsOpen,
    jobsRef: jobsRef ?? ownJobsRef,
  });
  const { state, isRunning, liveId, translation, showError } = screen;
  const { id, windows, prettified, work, capture, pending } = state;
  const isLive = id !== null && id === liveId;
  const { containerRef, onScroll } = useFollowTail(id, isLive, [
    windows,
    state.partial,
    translation.translations,
  ]);

  const paragraphs = useMemo(
    () => groupWindowsIntoParagraphs(windows),
    [windows],
  );
  const activeWork = work !== null && work.id === id ? work : null;
  const elapsed = useElapsedSeconds(
    (isLive ? state.capture?.started_at_ms : activeWork?.startedAt) ?? null,
  );

  const plainText = useMemo(() => plainTranscript(windows), [windows]);
  const { translationEnabled, translations, targetLanguage } = translation;
  const exportDocument = useMemo(() => {
    const isPaired =
      translationEnabled &&
      (translations.size > 0 || windows.some((window) => !window.outcome_ok));
    return {
      title: state.title,
      text:
        prettified ??
        meetingText(
          paragraphs,
          isPaired ? { entries: translations, language: targetLanguage } : null,
        ),
      mfu: state.mfu,
      cues: windows.filter((window) => window.outcome_ok),
    };
  }, [
    paragraphs,
    prettified,
    state.mfu,
    state.title,
    targetLanguage,
    translationEnabled,
    translations,
    windows,
  ]);

  async function handleExport() {
    showError(null);
    try {
      await saveExport(exportFileType, exportDocument);
    } catch (reason) {
      showError(reason);
    }
  }

  const captureHydrated = capture !== null;
  const isLocked = !captureHydrated || isRunning || pending === "start";
  const hasText = plainText.length > 0;
  const hasSpeech = windows.some(
    (window) => window.outcome_ok && window.text.length > 0,
  );
  const activeBusy = isRunning || work !== null;
  const ask = (kind: LibraryDialog["kind"]) =>
    id !== null && setDialog({ kind, id, title: state.title });
  const widget = streamingWidgetStatus(state);

  return (
    <div className="app streaming-view">
      <LibraryHeader
        noun="meeting"
        title={state.title}
        status={widget}
        timer={formatElapsedClock(elapsed)}
        sidebarOpen={sidebarOpen}
        newDisabled={!captureHydrated || pending === "create" || isRunning}
        settingsDisabled={!captureHydrated}
        editDisabled={id === null || activeBusy}
        onToggleSidebar={() => setSidebarOpen((value) => !value)}
        onNew={() => void screen.create()}
        onOpenSettings={onOpenSettings}
        onRename={() => ask("rename")}
        onDelete={() => ask("delete")}
      >
        <ActionIcon
          icon="record"
          label={
            id !== null && !isRunning && windows.length > 0 ? "Resume" : "Start"
          }
          onClick={() => void screen.start()}
          disabled={
            meetingTranscriptionActive ||
            isLocked ||
            pending === "create" ||
            // Its result would hide or miss what is said from now on.
            activeWork !== null
          }
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="square"
          label="Stop"
          onClick={() => void screen.stop()}
          disabled={!isRunning || pending === "stop"}
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="sparkles"
          label="Craft MFU"
          accent
          onClick={() => {
            handleToggleMfuPanel(true);
            void screen.craftMfu();
          }}
          disabled={isLocked || !hasSpeech || work !== null}
        />
        <span className="wp-sep" />
        <CopyButton
          text={copyContent(exportFileType, exportDocument)}
          resetKey={id}
          onError={showError}
          onCopied={() => showError(null)}
          disabled={!hasText}
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="download"
          label="Export transcript"
          onClick={() => void handleExport()}
          disabled={!hasText}
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="eraser"
          label="Clear meeting"
          onClick={() => ask("clear")}
          disabled={
            id === null ||
            activeBusy ||
            (windows.length === 0 && state.mfu === null && prettified === null)
          }
        />
      </LibraryHeader>
      <StreamingInfoBar
        sources={state.sources?.session_id === id ? state.sources : null}
        windows={windows}
        durationLabel={
          windows.length === 0 ? "—" : formatClockTime(windows.at(-1)!.end_ms)
        }
      />
      <div className="wp-main">
        {sidebarOpen && (
          <LibrarySidebar
            mode="streaming"
            noun="meeting"
            items={screen.sessions}
            activeId={id}
            durationOf={({ duration_ms }) =>
              formatClockTime(Math.max(0, duration_ms ?? 0))
            }
            statusOf={(session) => {
              if (session.id === liveId)
                return resolveStreamingWidgetStatus(
                  capture?.phase === "starting" ? "starting" : "on-air",
                );
              if (session.id === id) return widget;
              if (session.id === work?.id)
                return resolveStreamingWidgetStatus(
                  work.kind === "craft" ? "crafting" : "prettifying",
                );
              return resolveStreamingRowStatus(
                session.status,
                (session.duration_ms ?? 0) > 0,
              );
            }}
            onOpen={(target) => void screen.open(target)}
            onRename={(item) => setDialog({ kind: "rename", ...item })}
            onDelete={(item) => setDialog({ kind: "delete", ...item })}
            onSelectMeeting={onClose}
            onSelectRecorder={onSelectRecorder}
          />
        )}
        <section className="wp-workspace">
          <StreamingTranscriptPanel
            screen={screen}
            paragraphs={paragraphs}
            isLive={isLive}
            isLocked={isLocked}
            canEdit={!isLive && pending !== "start" && activeWork === null}
            canUseLlm={!isLocked && hasSpeech && work === null}
            containerRef={containerRef}
            onScroll={onScroll}
            mfuPanelVisible={mfuPanelVisible}
            onToggleMfuPanel={handleToggleMfuPanel}
          />
          {mfuPanelVisible && (
            <MfuPanel
              mfu={state.mfu}
              note={state.mfu?.outdated ? MFU_OUTDATED : undefined}
              disabled={isLive || activeWork !== null}
              onEdit={screen.editMfu}
            />
          )}
        </section>
      </div>
      <LibraryDialogs
        dialog={dialog}
        noun="meeting"
        deleteWarning="This permanently removes the meeting and its transcript."
        clearWarning="The transcript, translation, MFU, and Prettify result will be permanently removed. The empty meeting will stay in the list."
        onClose={() => setDialog(null)}
        onRename={screen.rename}
        onDelete={screen.remove}
        onClear={screen.clear}
      />
    </div>
  );
}
