import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  clearMeeting,
  createMeeting,
  deleteMeeting,
  generateMfu,
  getLiveCaptureSnapshot,
  getSettings,
  setSetting,
  listMeetings,
  listTranscriptPhrases,
  nameSpeaker,
  transcribeMeeting,
  diarizeMeeting,
  onLiveCaptureState,
  onOpenRecorderWorkspace,
  renameMeeting,
  type Meeting as PersistedMeeting,
  type MeetingSummary,
  type MeetingMfu,
  type Segment,
  type LiveCaptureSnapshot,
} from "./ipc";
import {
  isLiveCaptureActive,
  reconcileLiveCaptureSnapshot,
} from "./liveCaptureState";
import { AppModeView } from "./AppModeView";
import { applyTheme, type Theme } from "./theme";
import { applyStatusColors, parseStatusColors } from "./statusColors";
import { formatDuration } from "./format";
import { Icon } from "./Icon";
import { ConfirmDialog } from "./ConfirmDialog";
import { LibraryDialogs, type LibraryDialog } from "./LibraryDialogs";
import { TranscriptionWorkspace } from "./TranscriptionWorkspace";
import { speakerLabel } from "./speakerColors";
import { toSummary } from "./meetingUtils";
import { resolveMeetingStatus } from "./meetingStatus";
import type { StatusView } from "./status";
import { useModelAvailability } from "./useModelAvailability";
import { useMeetingAutosave } from "./useMeetingAutosave";
import { useFileDrop } from "./useFileDrop";
import { useMeetingSource } from "./useMeetingSource";
import { useMeetingSelection } from "./useMeetingSelection";
import { useTranscriptionEvents } from "./useTranscriptionEvents";
import {
  copyContent,
  saveExport,
  transcriptionText,
  type ExportFileType,
} from "./export";
export function App() {
  const [status, setStatus] = useState<
    { kind: "idle" } | { kind: "error"; message: string }
  >({ kind: "idle" });
  const [fileName, setFileName] = useState<string | null>(null);
  const [segments, setSegments] = useState<Segment[]>([]);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const [isStreamingOpen, setIsStreamingOpen] = useState(false);
  const [isRecorderOpen, setIsRecorderOpen] = useState(false);
  const [recorderStartPending, setRecorderStartPending] = useState(false);
  const [liveCaptureSnapshot, setLiveCaptureSnapshot] =
    useState<LiveCaptureSnapshot | null>(null);
  const isStreamingActive =
    liveCaptureSnapshot === null || isLiveCaptureActive(liveCaptureSnapshot);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [elapsed, setElapsed] = useState(0);
  const modelReady = useModelAvailability(isSettingsOpen);
  const [mfu, setMfu] = useState<MeetingMfu | null>(null);
  const [meetingSummaries, setMeetingSummaries] = useState<MeetingSummary[]>(
    [],
  );
  const [activeMeeting, setActiveMeeting] = useState<PersistedMeeting | null>(
    null,
  );
  const [editingSegmentIndex, setEditingSegmentIndex] = useState<number | null>(
    null,
  );
  const [dialog, setDialog] = useState<LibraryDialog | null>(null);
  const [isRepeatPending, setIsRepeatPending] = useState(false);
  const [diarizationWarning, setDiarizationWarning] = useState<string | null>(
    null,
  );
  const [exportFileType, setExportFileType] =
    useState<ExportFileType>("plain_text");
  const [mfuPanelVisible, setMfuPanelVisible] = useState(true);
  const [transcribingId, setTranscribingId] = useState<number | null>(null);
  const [transcribingPhase, setTranscribingPhase] = useState<
    "transcribing" | "diarizing"
  >("transcribing");
  const [transcribingProgress, setTranscribingProgress] = useState<
    number | null
  >(null);
  const [generatingMfuId, setGeneratingMfuId] = useState<number | null>(null);
  const isGeneratingMfu = generatingMfuId !== null;
  const [diarizingId, setDiarizingId] = useState<number | null>(null);
  const isDiarizing = diarizingId !== null;
  const libraryRevisionRef = useRef(0);
  const speakerNames = activeMeeting?.speaker_names;

  const {
    activeMeetingIdRef,
    meetingOpenGenerationRef,
    applyActiveMeeting,
    upsertSummary,
    openSelectedMeeting,
    clearActiveMeeting,
  } = useMeetingSelection({
    setActiveMeeting,
    setFileName,
    setSegments,
    setEditingSegmentIndex,
    setStatus,
    setMfu,
    setMeetingSummaries,
  });
  useTranscriptionEvents({
    transcribingId,
    activeMeetingIdRef,
    setTranscribingPhase,
    setTranscribingProgress,
    setActiveMeeting,
    setFileName,
    setSegments,
    setMfu,
    upsertSummary,
  });
  const { editSegment, editMfuField, flushMeetingWrites } = useMeetingAutosave({
    activeMeetingId: activeMeeting?.id,
    activeMeetingIdRef,
    mfu,
    setMfu,
    setSegments,
    onError: (message) => setStatus({ kind: "error", message }),
  });
  // Subscribe before reading the snapshot. Revision reconciliation closes the
  // event-between-listen-and-query race and keeps Settings locked even when
  // StreamingView is unmounted.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const applySnapshot = (incoming: LiveCaptureSnapshot) => {
      if (!cancelled) {
        setLiveCaptureSnapshot((current) =>
          reconcileLiveCaptureSnapshot(current, incoming),
        );
      }
    };
    void (async () => {
      try {
        const stopListening = await onLiveCaptureState(applySnapshot);
        if (cancelled) {
          stopListening();
          return;
        }
        unlisten = stopListening;
        applySnapshot(await getLiveCaptureSnapshot());
      } catch {
        // A failed lifecycle query does not manufacture an idle state. The
        // native coordinator remains authoritative and can recover on event.
      }
    })();
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void onOpenRecorderWorkspace(() => {
      setIsSettingsOpen(false);
      setIsStreamingOpen(false);
      setIsRecorderOpen(true);
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (
      transcribingId === null &&
      generatingMfuId === null &&
      diarizingId === null
    )
      return;
    setElapsed(0);
    const id = setInterval(() => setElapsed((e) => e + 1), 1000);
    return () => clearInterval(id);
  }, [transcribingId, generatingMfuId, diarizingId]);

  const refreshExportFileType = useCallback(async () => {
    try {
      const settings = await getSettings();
      setExportFileType(settings.export_file_type as ExportFileType);
    } catch {
      // Keep the previous selection; the export actions still work with it.
    }
  }, []);

  useEffect(() => {
    getSettings()
      .then((s) => {
        applyTheme(s.theme as Theme);
        applyStatusColors(parseStatusColors(s.status_colors));
        setMfuPanelVisible(s.mfu_panel_meeting ?? true);
      })
      .catch(() => setMfuPanelVisible(true));
    void refreshExportFileType();
  }, [refreshExportFileType]);

  const handleToggleMfuPanel = useCallback((next: boolean) => {
    setMfuPanelVisible(next);
    void (async () => {
      try {
        await setSetting("mfu_panel_meeting", next ? "true" : "false");
      } catch {
        // Best-effort persistence: the switch already reflects `next`.
      }
    })();
  }, []);

  useEffect(() => {
    let cancelled = false;

    async function loadMeetingLibrary() {
      const revision = libraryRevisionRef.current;
      try {
        const summaries = await listMeetings();
        if (cancelled || revision !== libraryRevisionRef.current) return;
        // The workspace is always backed by a real, persisted meeting. When the
        // library is empty we seed one so the initial meeting can be renamed or
        // deleted and never loses its transcript when another meeting is opened.
        if (summaries.length === 0) {
          const meeting = await createMeeting();
          if (cancelled || revision !== libraryRevisionRef.current) return;
          setMeetingSummaries([toSummary(meeting)]);
          applyActiveMeeting(meeting);
          return;
        }
        setMeetingSummaries(summaries);
        await openSelectedMeeting(summaries[0].id);
      } catch (error) {
        if (!cancelled) setStatus({ kind: "error", message: String(error) });
      }
    }

    void loadMeetingLibrary();
    return () => {
      cancelled = true;
      meetingOpenGenerationRef.current += 1;
    };
  }, [applyActiveMeeting, meetingOpenGenerationRef, openSelectedMeeting]);
  function resolveSpeakerLabel(speakerId: number): string {
    return speakerNames?.[speakerId] ?? speakerLabel(speakerId);
  }

  async function renameSpeaker(speakerId: number, name: string) {
    if (!activeMeeting) return;
    const id = activeMeeting.id;
    try {
      const { speaker_names } = await nameSpeaker(id, speakerId, name);
      // Only the names: the editor may hold text that is not saved yet.
      setActiveMeeting((current) =>
        current?.id === id ? { ...current, speaker_names } : current,
      );
    } catch (error) {
      if (activeMeetingIdRef.current === id)
        setStatus({ kind: "error", message: String(error) });
    }
  }

  // The single rendering both export-to-file and the header copy button use,
  // so the two can never drift apart (WP-15).
  const exportDocument = useMemo(
    () => ({
      title: activeMeeting?.title ?? "",
      text: transcriptionText(exportFileType, segments, resolveSpeakerLabel),
      mfu,
      cues: [],
    }),
    [activeMeeting?.title, exportFileType, segments, mfu, speakerNames],
  );

  const durationLabel = useMemo(() => {
    if (segments.length === 0) return "—";
    return formatDuration(segments[segments.length - 1].end_ms);
  }, [segments]);

  function handleTranscribeRequest() {
    if (hasTranscript) setIsRepeatPending(true);
    else void handleTranscribe();
  }

  function handleReplaceConfirmed() {
    if (source.replacement !== null) return source.confirmReplacement();
    setIsRepeatPending(false);
    void handleTranscribe();
  }

  async function handleTranscribe() {
    if (isStreamingActive || !activeMeeting?.source_path) return;
    const id = activeMeeting.id;
    const previous = segments;
    try {
      setTranscribingId(id);
      setTranscribingPhase("transcribing");
      setTranscribingProgress(0);
      setStatus({ kind: "idle" });
      // A debounced edit must not land on top of the new transcript.
      await flushMeetingWrites(id);
      // Another item may have been opened while the save was in flight.
      if (activeMeetingIdRef.current === id) setSegments([]);
      const { meeting, diarization_warning } = await transcribeMeeting(id);
      upsertSummary(meeting);
      // The user may have opened another meeting while this ran; the result
      // only takes over the workspace if its meeting is still the one on
      // screen. Either way the sidebar summary above is refreshed.
      if (activeMeetingIdRef.current === meeting.id) {
        applyActiveMeeting(meeting);
        if (diarization_warning) setDiarizationWarning(diarization_warning);
      }
    } catch (e) {
      // The same rule on the way out: a failure belongs to the meeting that
      // was transcribing. Reporting it against whatever the user has opened
      // since would blame a meeting that never ran.
      if (activeMeetingIdRef.current === id) {
        // Nothing was saved, so the previous transcript is still the stored one.
        setSegments(previous);
        setStatus({ kind: "error", message: String(e) });
      }
    } finally {
      setTranscribingProgress(null);
      setTranscribingId(null);
    }
  }

  async function handleGenerateMfu() {
    if (!activeMeeting) return;
    const id = activeMeeting.id;
    // A hidden panel is auto-revealed so the generated result is never left
    // behind it — the generation itself is unaffected either way (DoD 4).
    handleToggleMfuPanel(true);
    try {
      setGeneratingMfuId(id);
      setStatus({ kind: "idle" });
      await flushMeetingWrites(id);
      const meeting = await generateMfu(id);
      upsertSummary(meeting);
      if (activeMeetingIdRef.current === meeting.id) {
        setMfu(meeting.mfu ?? null);
      }
    } catch (e) {
      if (activeMeetingIdRef.current === id)
        setStatus({ kind: "error", message: String(e) });
    } finally {
      setGeneratingMfuId(null);
    }
  }

  // Re-runs speaker identification alone on the active meeting's existing
  // transcript — the header "Diarize" action, separate from the diarization
  // pass folded into Transcribe.
  async function handleDiarize() {
    if (!activeMeeting) return;
    const id = activeMeeting.id;
    try {
      setDiarizingId(id);
      setStatus({ kind: "idle" });
      await flushMeetingWrites(id);
      const { meeting, diarization_warning } = await diarizeMeeting(id);
      upsertSummary(meeting);
      if (activeMeetingIdRef.current === meeting.id) {
        applyActiveMeeting(meeting);
        if (diarization_warning) setDiarizationWarning(diarization_warning);
      }
    } catch (e) {
      if (activeMeetingIdRef.current === id)
        setStatus({ kind: "error", message: String(e) });
    } finally {
      setDiarizingId(null);
    }
  }

  async function handleCreateMeeting(): Promise<PersistedMeeting | null> {
    libraryRevisionRef.current += 1;
    const generation = ++meetingOpenGenerationRef.current;
    try {
      const meeting = await createMeeting();
      upsertSummary(meeting);
      if (generation === meetingOpenGenerationRef.current) {
        applyActiveMeeting(meeting);
      }
      return meeting;
    } catch (error) {
      if (generation === meetingOpenGenerationRef.current) {
        setStatus({ kind: "error", message: String(error) });
      }
      return null;
    }
  }

  async function rename(id: number, title: string) {
    const renamed = await renameMeeting(id, title);
    setMeetingSummaries((previous) =>
      previous.map((summary) =>
        summary.id === id ? { ...summary, title: renamed.title } : summary,
      ),
    );
    // Only the title: the editor may hold text that is not saved yet.
    setActiveMeeting((current) =>
      current?.id === id ? { ...current, title: renamed.title } : current,
    );
  }

  async function remove(id: number) {
    try {
      await deleteMeeting(id);
    } catch (error) {
      setStatus({ kind: "error", message: String(error) });
      throw error;
    }
    // An earlier request to open the deleted item must not bring it back.
    meetingOpenGenerationRef.current += 1;
    const remaining = meetingSummaries.filter((meeting) => meeting.id !== id);
    setMeetingSummaries(remaining);
    if (activeMeetingIdRef.current !== id) return;
    clearActiveMeeting();
    // The workspace always shows a stored item, so the last one is replaced.
    if (remaining[0]) await openSelectedMeeting(remaining[0].id);
    else await handleCreateMeeting();
  }

  async function clear(id: number) {
    try {
      await flushMeetingWrites(id);
      const meeting = await clearMeeting(id);
      if (activeMeetingIdRef.current === id) applyActiveMeeting(meeting);
      upsertSummary(meeting);
    } catch (error) {
      setStatus({ kind: "error", message: String(error) });
    }
  }

  async function handleSave() {
    if (!activeMeeting) return;
    const { id, title } = activeMeeting;
    try {
      // Blocks on the screen can last for minutes; subtitles need the phrases.
      await flushMeetingWrites(id);
      const cues = (await listTranscriptPhrases(id)).map((phrase) => ({
        ...phrase,
        speaker:
          phrase.speaker_id === undefined
            ? undefined
            : resolveSpeakerLabel(phrase.speaker_id),
      }));
      await saveExport(
        exportFileType,
        { ...exportDocument, cues },
        fileName?.replace(/\.[^.]+$/, "") ?? title,
      );
    } catch (error) {
      setStatus({ kind: "error", message: String(error) });
    }
  }

  const source = useMeetingSource({
    active: activeMeeting,
    activeMeetingIdRef,
    hasContent: segments.length > 0 || mfu !== null,
    applyActiveMeeting,
    upsertSummary,
    flushMeetingWrites,
    createEmpty: handleCreateMeeting,
    onError: (message) => setStatus({ kind: "error", message }),
  });
  const isDropTarget = useFileDrop(
    !isRecorderOpen && !isStreamingOpen && !isSettingsOpen,
    (paths) => void source.addFiles(paths),
    (message) => setStatus({ kind: "error", message }),
  );

  const busy = transcribingId !== null || isGeneratingMfu || isDiarizing;
  const activeIsTranscribing =
    activeMeeting !== null && transcribingId === activeMeeting.id;
  const activeIsGeneratingMfu =
    activeMeeting !== null && generatingMfuId === activeMeeting.id;
  const activeIsDiarizing =
    activeMeeting !== null && diarizingId === activeMeeting.id;
  const hasTranscript = segments.length > 0;
  const meetingTitle = activeMeeting?.title ?? "New Transcription";

  const headerStatus: StatusView | null = useMemo(() => {
    if (activeIsGeneratingMfu)
      return resolveMeetingStatus(undefined, "crafting");
    if (activeIsDiarizing) return resolveMeetingStatus(undefined, "diarizing");
    if (activeIsTranscribing)
      return resolveMeetingStatus(undefined, transcribingPhase);
    if (modelReady.transcription === false)
      return resolveMeetingStatus(undefined, "no-model");
    if (status.kind === "error")
      return resolveMeetingStatus(activeMeeting?.status, "error");
    if (!activeMeeting) return null;
    return resolveMeetingStatus(activeMeeting.status);
  }, [
    activeIsGeneratingMfu,
    activeIsDiarizing,
    activeIsTranscribing,
    transcribingPhase,
    modelReady.transcription,
    status,
    activeMeeting,
  ]);

  function closeSettings() {
    setIsSettingsOpen(false);
    void refreshExportFileType();
  }

  const modeProps = {
    exportFileType,
    settingsOpen: isSettingsOpen,
    meetingTranscriptionActive: transcribingId !== null,
    recorderStartPending,
    onRecorderStartPendingChange: setRecorderStartPending,
    onSelectMeeting: () => setIsRecorderOpen(false),
    onCloseStreaming: () => setIsStreamingOpen(false),
    onSelectStreaming: () => {
      setIsRecorderOpen(false);
      setIsStreamingOpen(true);
    },
    onSelectRecorder: () => {
      setIsStreamingOpen(false);
      setIsRecorderOpen(true);
    },
    onOpenSettings: () => setIsSettingsOpen(true),
    onCloseSettings: closeSettings,
  };
  if (isRecorderOpen) return <AppModeView mode="recorder" {...modeProps} />;
  if (isStreamingOpen) return <AppModeView mode="streaming" {...modeProps} />;
  if (isSettingsOpen) return <AppModeView mode="settings" {...modeProps} />;

  return (
    <div className="app">
      {isDropTarget && (
        <div className="wp-drop-target" role="status">
          <Icon name="download" size={32} />
          <p>Drop audio or video files to add them</p>
        </div>
      )}
      <TranscriptionWorkspace
        sidebarOpen={sidebarOpen}
        onToggleSidebar={() => setSidebarOpen((open) => !open)}
        onCreate={() => void handleCreateMeeting()}
        busy={busy}
        onOpenSettings={() => setIsSettingsOpen(true)}
        meetingTitle={meetingTitle}
        activeMeeting={activeMeeting}
        activeIsTranscribing={activeIsTranscribing}
        activeIsDiarizing={activeIsDiarizing}
        isGeneratingMfu={isGeneratingMfu}
        onAsk={setDialog}
        headerStatus={headerStatus}
        transcribingProgress={transcribingProgress}
        elapsed={elapsed}
        transcribingPhase={transcribingPhase}
        onTranscribe={handleTranscribeRequest}
        isStreamingActive={isStreamingActive}
        transcriptionModelReady={modelReady.transcription}
        onGenerateMfu={handleGenerateMfu}
        hasTranscript={hasTranscript}
        llmModelReady={modelReady.llm}
        exportText={copyContent(exportFileType, exportDocument)}
        status={status}
        onStatusError={(message) => setStatus({ kind: "error", message })}
        onSave={handleSave}
        mfu={mfu}
        fileName={fileName}
        onChooseFile={() => void source.chooseFile()}
        onRemoveFile={source.removeFile}
        durationLabel={durationLabel}
        setIsStreamingOpen={setIsStreamingOpen}
        setIsRecorderOpen={setIsRecorderOpen}
        meetingSummaries={meetingSummaries}
        transcribingId={transcribingId}
        diarizingId={diarizingId}
        generatingMfuId={generatingMfuId}
        onOpenMeeting={(id) => void openSelectedMeeting(id)}
        segments={segments}
        editingSegmentIndex={editingSegmentIndex}
        setEditingSegmentIndex={setEditingSegmentIndex}
        resolveSpeakerLabel={resolveSpeakerLabel}
        renameSpeaker={(id, name) => void renameSpeaker(id, name)}
        editSegment={editSegment}
        diarizationModelReady={modelReady.diarization}
        onDiarize={handleDiarize}
        mfuPanelVisible={mfuPanelVisible}
        onToggleMfuPanel={handleToggleMfuPanel}
        editMfuField={editMfuField}
      />

      <LibraryDialogs
        dialog={dialog}
        noun="transcription"
        deleteWarning="This permanently removes the transcription and its transcript."
        clearWarning="The transcript and MFU will be permanently removed. The transcription and its source file will stay available."
        onClose={() => setDialog(null)}
        onRename={rename}
        onDelete={remove}
        onClear={clear}
      />
      {(source.replacement !== null || isRepeatPending) && (
        <ConfirmDialog
          label="Replace transcript"
          title={
            isRepeatPending ? "Transcribe again?" : "Replace the source file?"
          }
          description="The current transcript with your edits, speaker names and MFU will be permanently replaced."
          confirmLabel={isRepeatPending ? "Transcribe" : "Replace file"}
          destructive
          onCancel={() => {
            source.cancelReplacement();
            setIsRepeatPending(false);
          }}
          onConfirm={handleReplaceConfirmed}
        />
      )}
      {diarizationWarning && (
        <ConfirmDialog
          label="Speaker identification issue"
          title="Speaker identification issue"
          description={diarizationWarning}
          confirmLabel="OK"
          destructive={false}
          showCancel={false}
          onCancel={() => setDiarizationWarning(null)}
          onConfirm={() => setDiarizationWarning(null)}
        />
      )}
    </div>
  );
}
