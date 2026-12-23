import { useMemo, useState, type FormEvent } from "react";
import {
  copyContent,
  meetingText,
  saveExport,
  type ExportFileType,
} from "./export";
import { MfuPanel } from "./MfuPanel";
import { groupWindowsIntoParagraphs } from "./paragraphs";
import {
  StreamingDialogs,
  type StreamingDialogTarget,
} from "./StreamingDialogs";
import { StreamingHeader } from "./StreamingHeader";
import { StreamingInfoBar } from "./StreamingInfoBar";
import { streamingWidgetStatus } from "./streamingScreen";
import { StreamingSidebar } from "./StreamingSidebar";
import { formatClockTime, plainTranscript } from "./streamingText";
import { StreamingTranscriptPanel } from "./StreamingTranscriptPanel";
import { useElapsedSeconds } from "./useElapsedSeconds";
import { useFollowTail } from "./useFollowTail";
import { useStreamingPreferences } from "./useStreamingPreferences";
import { useStreamingScreen } from "./useStreamingScreen";

const MFU_OUTDATED =
  "The meeting continued after this MFU. Craft it again to include the new part.";

export function StreamingView({
  onClose,
  onOpenSettings,
  onSelectRecorder,
  meetingTranscriptionActive = false,
  settingsOpen = false,
  exportFileType = "plain_text",
}: {
  exportFileType?: ExportFileType;
  settingsOpen?: boolean;
  onClose: () => void;
  onOpenSettings: () => void;
  onSelectRecorder?: () => void;
  meetingTranscriptionActive?: boolean;
}) {
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const { mfuPanelVisible, handleToggleMfuPanel } = useStreamingPreferences();
  const [renameTarget, setRenameTarget] =
    useState<StreamingDialogTarget | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [renameError, setRenameError] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] =
    useState<StreamingDialogTarget | null>(null);
  const [isClearing, setIsClearing] = useState(false);

  const screen = useStreamingScreen({ settingsOpen });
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
    isLive ? state.captureStartedAt : (activeWork?.startedAt ?? null),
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

  function openRename(target: StreamingDialogTarget) {
    setRenameTarget(target);
    setRenameDraft(target.title);
    setRenameError(null);
  }

  async function submitRename(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!renameTarget) return;
    const title = renameDraft.trim();
    if (!title) return setRenameError("Meeting title is required");
    if (Array.from(title).length > 120)
      return setRenameError("Meeting title must be 120 characters or fewer");
    showError(null);
    try {
      await screen.rename(renameTarget.id, title);
      setRenameTarget(null);
    } catch (reason) {
      showError(reason);
    }
  }

  async function confirmDelete() {
    if (!deleteTarget) return;
    await screen.remove(deleteTarget.id);
    setDeleteTarget(null);
  }

  async function confirmClear() {
    await screen.clear();
    setIsClearing(false);
  }

  const captureHydrated = capture !== null;
  const isLocked = !captureHydrated || isRunning || pending === "start";
  const hasText = plainText.length > 0;
  const hasSpeech = windows.some(
    (window) => window.outcome_ok && window.text.length > 0,
  );
  const activeBusy = isRunning || work !== null;
  const opened = id === null ? null : { id, title: state.title };
  const widget = streamingWidgetStatus(state);

  return (
    <div className="app streaming-view">
      <StreamingHeader
        activeId={id}
        activeTitle={state.title}
        activeBusy={activeBusy}
        captureHydrated={captureHydrated}
        busy={pending === "create"}
        isRunning={isRunning}
        isStartPending={pending === "start"}
        isStopPending={pending === "stop"}
        meetingTranscriptionActive={meetingTranscriptionActive}
        sidebarOpen={sidebarOpen}
        elapsed={elapsed}
        widget={widget}
        windowsCount={windows.length}
        exportText={copyContent(exportFileType, exportDocument)}
        hasText={hasText}
        craftDisabled={isLocked || !hasSpeech || work !== null}
        canClear={
          id !== null &&
          !activeBusy &&
          (windows.length > 0 || state.mfu !== null || prettified !== null)
        }
        onToggleSidebar={() => setSidebarOpen((value) => !value)}
        onCreate={() => void screen.create()}
        onOpenSettings={onOpenSettings}
        onRename={() => opened && openRename(opened)}
        onDelete={() => setDeleteTarget(opened)}
        onStart={() => void screen.start()}
        onStop={() => void screen.stop()}
        onCraft={() => {
          handleToggleMfuPanel(true);
          void screen.craftMfu();
        }}
        onExport={() => void handleExport()}
        onClear={() => setIsClearing(true)}
        onError={showError}
      />
      <StreamingInfoBar
        sources={state.sources?.session_id === id ? state.sources : null}
        durationLabel={
          windows.length === 0 ? "—" : formatClockTime(windows.at(-1)!.end_ms)
        }
      />
      <div className="wp-main">
        {sidebarOpen && (
          <StreamingSidebar
            sessions={screen.sessions}
            activeId={id}
            liveId={liveId}
            isStarting={capture?.phase === "starting"}
            activeWidget={widget}
            onOpen={(target) => void screen.open(target)}
            onRename={(target, title) => openRename({ id: target, title })}
            onDelete={(target, title) => setDeleteTarget({ id: target, title })}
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
      <StreamingDialogs
        renameTarget={renameTarget}
        renameDraft={renameDraft}
        renameError={renameError}
        onRenameDraftChange={(value) => {
          setRenameDraft(value);
          setRenameError(null);
        }}
        onRenameCancel={() => setRenameTarget(null)}
        onSaveRename={(event) => void submitRename(event)}
        deleteTarget={deleteTarget}
        onDeleteCancel={() => setDeleteTarget(null)}
        onDelete={confirmDelete}
        clearPending={isClearing}
        hasActiveSession={id !== null}
        onClearCancel={() => setIsClearing(false)}
        onClear={confirmClear}
      />
    </div>
  );
}
