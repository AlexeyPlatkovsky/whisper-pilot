import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type SetStateAction,
} from "react";
import {
  acceptRecorderPolish,
  clearRecorderRecording,
  deleteRecorderSession,
  exportRecorderWav,
  generateRecorderPolish,
  listRecorderSessions,
  onRecorderError,
  onRecorderPartial,
  onRecorderSegmentCommitted,
  onRecorderSessionChanged,
  openRecorderSession,
  recoverRecorderSession,
  renameRecorderSession,
  revertRecorderPolish,
  stopRecorderSession,
  type RecorderSession,
  type RecorderSessionSummary,
  type RecorderStatus,
} from "./ipc";
import {
  POLISHING,
  persistedRecorderStatus,
  recorderCaptureStatus,
  resolveRecorderError,
  resolveRecorderStatus,
} from "./recorderStatus";
import { ActionIcon } from "./ActionIcon";
import { CopyButton } from "./CopyButton";
import { LibraryDialogs, type LibraryDialog } from "./LibraryDialogs";
import { LibraryHeader } from "./LibraryHeader";
import { LibrarySidebar } from "./LibrarySidebar";
import { RecorderInfoBar } from "./RecorderInfoBar";
import {
  createRecorderDraftAction,
  runRecorderAction,
  startRecorderCaptureAction,
} from "./recorderCaptureActions";
import { RecorderTranscriptPanel } from "./RecorderTranscriptPanel";
import { copyContent, saveExport, type ExportFileType } from "./export";
import { formatDuration, formatElapsedClock } from "./format";
import { useElapsedSeconds } from "./useElapsedSeconds";
import { useFollowTail } from "./useFollowTail";
import { useIpcListeners } from "./useIpcListeners";
import { useLiveCapture } from "./useLiveCapture";
import { usePartialText } from "./usePartialText";
import { useRecorderEdits } from "./useRecorderEdits";
import { useRecordingPlayback } from "./useRecordingPlayback";
import { groupWindowsIntoParagraphs } from "./paragraphs";

/** The Prettify of a recording. It goes on while another mode is on screen, and
 * its failure waits until the recording is open again. */
interface Polishing {
  /** The recording that is being polished. */
  id: number | null;
  errors: Record<number, string>;
}

export type RecorderPolishing = [
  Polishing,
  Dispatch<SetStateAction<Polishing>>,
];

export const NO_POLISHING: Polishing = { id: null, errors: {} };

interface RecorderViewProps {
  polishing?: RecorderPolishing;
  exportFileType?: ExportFileType;
  onSelectMeeting: () => void;
  onSelectStreaming: () => void;
  onOpenSettings: () => void;
  meetingTranscriptionActive: boolean;
  recorderStartPending?: boolean;
  onRecorderStartPendingChange?: (pending: boolean) => void;
}

export function RecorderView({
  onSelectMeeting,
  onSelectStreaming,
  onOpenSettings,
  meetingTranscriptionActive,
  recorderStartPending = false,
  exportFileType = "plain_text",
  onRecorderStartPendingChange = () => {},
  polishing,
}: RecorderViewProps) {
  const [error, setError] = useState<string | null>(null);
  const [sessions, setSessions] = useState<RecorderSessionSummary[]>([]);
  const [sessionsHydrated, setSessionsHydrated] = useState(false);
  const [active, setActive] = useState<RecorderSession | null>(null);
  const snapshot = useLiveCapture((reason) => setError(String(reason)));
  const { partial, showPartial, clearPartial } = usePartialText();
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [dialog, setDialog] = useState<LibraryDialog | null>(null);
  const ownPolishing = useState(NO_POLISHING);
  const [{ id: polishingId, errors: polishErrors }, setPolishing] =
    polishing ?? ownPolishing;
  const [creatingDraft, setCreatingDraft] = useState(false);
  const [startPending, setStartPending] = useState(false);
  const partialRevision = useRef(-1);
  const activeId = useRef<number | null>(null);
  const libraryRevision = useRef(0);
  const initialSelectionAttempted = useRef(false);
  const openRequest = useRef(0);
  // A delete may finish while an earlier `openRecorderSession` request is
  // still resolving. Keep the invalidation scoped to that id so a later open
  // for a different row remains valid.
  const deletedSessionIds = useRef(new Set<number>());
  const activeStatus = useRef<RecorderStatus | null>(null);
  const startPendingRef = useRef(false);
  const { edits, edit, saveEdit, discardEdits, flushEdits } = useRecorderEdits({
    onSaved: (sessionId, stored) =>
      setActive((current) =>
        current?.id === sessionId
          ? {
              ...current,
              segments: current.segments.map((segment) =>
                segment.id === stored.id ? stored : segment,
              ),
            }
          : current,
      ),
    onError: (sessionId, reason) => {
      if (activeId.current === sessionId) setError(String(reason));
    },
  });

  const upsertSession = useCallback((session: RecorderSessionSummary) => {
    if (deletedSessionIds.current.has(session.id)) return;
    libraryRevision.current += 1;
    setSessions((current) => [
      session,
      ...current.filter((item) => item.id !== session.id),
    ]);
  }, []);

  const displaySession = useCallback(
    (session: RecorderSession) => {
      if (activeId.current !== session.id) discardEdits();
      if (activeId.current !== session.id || session.status !== "recording") {
        clearPartial();
        partialRevision.current = -1;
      }
      activeId.current = session.id;
      activeStatus.current = session.status;
      setActive(session);
    },
    [clearPartial, discardEdits],
  );

  useEffect(() => {
    let cancelled = false;
    const hydrationRevision = libraryRevision.current;
    void listRecorderSessions()
      .then((items) => {
        // A slow initial list must not replace an item created, renamed,
        // deleted, or received through an event while that list was in flight.
        if (!cancelled && libraryRevision.current === hydrationRevision) {
          setSessions(items);
        }
      })
      .catch((reason) => {
        if (!cancelled) setError(String(reason));
      })
      .finally(() => {
        if (!cancelled) setSessionsHydrated(true);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useIpcListeners(
    () => [
      () =>
        onRecorderSessionChanged((session) => {
          if (deletedSessionIds.current.has(session.id)) return;
          upsertSession(session);
          if (
            activeId.current === session.id ||
            session.status === "recording"
          ) {
            openRequest.current += 1;
            displaySession(session);
          }
        }),
      () =>
        onRecorderSegmentCommitted((segment) => {
          if (activeId.current !== segment.session_id) return;
          setActive((current) => {
            if (current?.id !== segment.session_id) return current;
            const others = current.segments.filter(
              ({ id }) => id !== segment.id,
            );
            return { ...current, segments: [...others, segment] };
          });
          clearPartial();
        }),
      () =>
        onRecorderPartial(({ session_id, revision, text }) => {
          if (
            activeId.current !== session_id ||
            activeStatus.current !== "recording" ||
            revision <= partialRevision.current
          )
            return;
          partialRevision.current = revision;
          showPartial(text);
        }),
      () =>
        onRecorderError(({ session_id, message }) => {
          if (session_id === undefined || session_id === activeId.current)
            setError(message);
        }),
    ],
    (reason) => setError(String(reason)),
  );

  /** Null when it fails, or when another choice was made meanwhile. */
  const openSession = useCallback(
    async (id: number) => {
      initialSelectionAttempted.current = true;
      const request = ++openRequest.current;
      const isWanted = () =>
        request === openRequest.current && !deletedSessionIds.current.has(id);
      try {
        const session = await openRecorderSession(id);
        if (!isWanted()) return null;
        displaySession(session);
        return session;
      } catch (reason) {
        if (isWanted()) setError(String(reason));
        return null;
      }
    },
    [displaySession],
  );

  const openId = active?.id;
  const polishError = openId === undefined ? undefined : polishErrors[openId];
  useEffect(() => {
    if (openId === undefined || polishError === undefined) return;
    setError(polishError);
    setPolishing(({ id, errors: { [openId]: _shown, ...errors } }) => ({
      id,
      errors,
    }));
  }, [openId, polishError, setPolishing]);

  // A start that fails deletes the recording it has created.
  const capturedId =
    snapshot?.source === "recorder" &&
    (snapshot.phase === "capturing" || snapshot.phase === "stopping")
      ? snapshot.session_id
      : null;
  useEffect(() => {
    if (capturedId === null) return;
    void openSession(capturedId).then(
      (session) => session && upsertSession(session),
    );
  }, [capturedId, openSession, snapshot?.generation, upsertSession]);

  const ownsCapture =
    snapshot?.source === "recorder" &&
    snapshot.phase !== "idle" &&
    snapshot.phase !== "error";
  const captureBusy =
    snapshot === null ||
    meetingTranscriptionActive ||
    (snapshot.phase !== "idle" && snapshot.phase !== "error");
  const activePolishing = active !== null && polishingId === active.id;
  // A prettified text that comes after more speech would hide it.
  const selectedSessionCanStart =
    !active || (active.status === "completed" && !activePolishing);
  const canStart =
    selectedSessionCanStart &&
    !captureBusy &&
    !startPending &&
    !recorderStartPending;
  const canStop = ownsCapture && snapshot?.phase === "capturing";

  const { containerRef, onScroll } = useFollowTail(
    active?.id ?? null,
    ownsCapture,
    [active?.segments, partial],
  );

  const playback = useRecordingPlayback(active);
  const recordedMs = active?.duration_ms ?? 0;
  const recordingSeconds = useElapsedSeconds(
    canStop ? (snapshot.started_at_ms ?? null) : null,
  );
  const elapsed = canStop ? recordingSeconds : Math.floor(recordedMs / 1000);

  useEffect(() => {
    if (
      !sessionsHydrated ||
      snapshot === null ||
      initialSelectionAttempted.current
    ) {
      return;
    }
    initialSelectionAttempted.current = true;
    if (ownsCapture || activeId.current !== null) return;
    const first =
      sessions.find(({ id }) => id === snapshot.session_id) ?? sessions[0];
    if (first) void openSession(first.id);
  }, [openSession, ownsCapture, sessions, sessionsHydrated, snapshot]);

  async function newRecording() {
    if (ownsCapture || creatingDraft) return;
    setError(null);
    setCreatingDraft(true);
    await createRecorderDraftAction({
      onCreated: (draft) => {
        openRequest.current += 1;
        deletedSessionIds.current.delete(draft.id);
        displaySession(draft);
        upsertSession(draft);
      },
      onError: (error) => setError(String(error)),
    });
    setCreatingDraft(false);
  }

  async function start() {
    if (startPendingRef.current || !selectedSessionCanStart) return;
    startPendingRef.current = true;
    setStartPending(true);
    onRecorderStartPendingChange(true);
    setError(null);
    // The backend refuses edits once the session is live.
    await flushEdits();
    await startRecorderCaptureAction({
      sessionId: active?.id,
      onStarted: (session) => {
        displaySession(session);
        upsertSession(session);
      },
      onError: (error) => setError(String(error)),
    });
    startPendingRef.current = false;
    setStartPending(false);
    onRecorderStartPendingChange(false);
  }

  const stop = () => runRecorderAction(stopRecorderSession, setError);

  async function rename(id: number, title: string) {
    const renamed = await renameRecorderSession(id, title);
    upsertSession(renamed);
    if (activeId.current === id) displaySession(renamed);
  }

  async function remove(id: number) {
    // Guard the in-flight initial list before the destructive IPC awaits.
    // Otherwise an old list response can resurrect an item just deleted here.
    libraryRevision.current += 1;
    setError(null);
    try {
      await deleteRecorderSession(id);
      deletedSessionIds.current.add(id);
      setSessions((items) => items.filter((item) => item.id !== id));
      if (activeId.current === id) {
        activeId.current = null;
        activeStatus.current = null;
        setActive(null);
        clearPartial();
      }
    } catch (reason) {
      setError(String(reason));
      if (activeId.current === id) {
        try {
          const refreshed = await openRecorderSession(id);
          displaySession(refreshed);
          upsertSession(refreshed);
        } catch {
          // Keep the original actionable cleanup error visible.
        }
      }
    }
  }

  const transcriptParagraphs = useMemo(
    () =>
      groupWindowsIntoParagraphs(
        (active?.segments ?? []).map((segment) => ({
          ...segment,
          outcome_ok: true,
        })),
      ),
    [active?.segments],
  );
  const rawTranscript = useMemo(
    () =>
      transcriptParagraphs
        .map((paragraph) =>
          paragraph
            .map((segment) => (edits[segment.id] ?? segment.text).trim())
            .filter(Boolean)
            .join(" "),
        )
        .filter(Boolean)
        .join("\n\n"),
    [edits, transcriptParagraphs],
  );
  const exportDocument = {
    title: active?.title ?? "",
    text: active?.polished_text ?? rawTranscript,
    cues: (active?.segments ?? []).map((segment) => ({
      start_ms: (segment.start_sample / active!.sample_rate) * 1000,
      end_ms: (segment.end_sample / active!.sample_rate) * 1000,
      text: edits[segment.id] ?? segment.text,
    })),
  };
  const hasPendingSegmentEdits = Object.keys(edits).length > 0;
  const destructiveDisabled =
    active?.status === "recording" ||
    active?.status === "finalizing" ||
    (ownsCapture && active?.id === snapshot?.session_id);
  // The model is process-wide single-flight even though the visible status is
  // owned by the recording which started the operation.
  const polishBusy = polishingId !== null;
  const widget = resolveRecorderStatus(active, snapshot, activePolishing);
  const snapshotWidget = recorderCaptureStatus(snapshot);
  const effectiveError = resolveRecorderError(error, snapshot, active);

  async function recover() {
    if (!active) return;
    const sessionId = active.id;
    setError(null);
    try {
      // Rebuilding the text can take minutes; the user may open another row.
      const recovered = await recoverRecorderSession(sessionId);
      if (activeId.current === sessionId) displaySession(recovered);
      upsertSession(recovered);
    } catch (reason) {
      if (activeId.current === sessionId) setError(String(reason));
    }
  }

  const exportWav = () =>
    active && runRecorderAction(() => exportRecorderWav(active.id), setError);

  async function exportTranscript() {
    if (!active) return;
    setError(null);
    try {
      await saveExport(exportFileType, exportDocument);
    } catch (reason) {
      setError(String(reason));
    }
  }

  async function polish(job: (id: number) => Promise<RecorderSession>) {
    if (!active) return;
    const { id } = active;
    setError(null);
    setPolishing(({ errors }) => ({ id, errors }));
    try {
      const updated = await job(id);
      if (activeId.current === id) {
        discardEdits();
        displaySession(updated);
        upsertSession(updated);
      }
      setPolishing(({ errors }) => ({ id: null, errors }));
    } catch (reason) {
      setPolishing(({ errors }) => ({
        id: null,
        errors: { ...errors, [id]: String(reason) },
      }));
    }
  }

  const prettify = () =>
    polish(async (id) =>
      acceptRecorderPolish(id, await generateRecorderPolish(id)),
    );
  const restoreOriginal = () => polish(revertRecorderPolish);

  async function clear(id: number) {
    setError(null);
    try {
      const cleared = await clearRecorderRecording(id);
      if (activeId.current === id) {
        discardEdits();
        displaySession(cleared);
      }
      upsertSession(cleared);
    } catch (reason) {
      setError(String(reason));
    }
  }

  const text = copyContent(exportFileType, exportDocument);
  const changeDisabled = !active || destructiveDisabled;
  const isTextBusy = polishBusy || hasPendingSegmentEdits;
  const ask = (kind: LibraryDialog["kind"]) =>
    active && setDialog({ kind, id: active.id, title: active.title });

  return (
    <div className="app recorder-view">
      <LibraryHeader
        noun="recording"
        title={active?.title ?? "New recording"}
        status={widget}
        timer={formatElapsedClock(elapsed)}
        sidebarOpen={sidebarOpen}
        newDisabled={ownsCapture || creatingDraft}
        settingsDisabled={snapshot === null}
        editDisabled={changeDisabled}
        onToggleSidebar={() => setSidebarOpen((value) => !value)}
        onNew={() => void newRecording()}
        onOpenSettings={onOpenSettings}
        onRename={() => ask("rename")}
        onDelete={() => ask("delete")}
      >
        <ActionIcon
          icon="record"
          label={active && !active.is_draft ? "Continue" : "Start"}
          onClick={() => void start()}
          disabled={!canStart}
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="square"
          label="Stop"
          onClick={() => void stop()}
          disabled={!canStop}
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="sparkles"
          label="Prettify transcript"
          accent
          onClick={() => void prettify()}
          disabled={
            changeDisabled ||
            isTextBusy ||
            // The result would miss, and then hide, what is said next.
            startPending ||
            recorderStartPending ||
            !rawTranscript.trim()
          }
        />
        <span className="wp-sep" />
        <CopyButton
          text={text}
          resetKey={active?.id ?? null}
          onError={setError}
          onCopied={() => setError(null)}
          disabled={!exportDocument.text.trim()}
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="download"
          label="Export transcript"
          onClick={() => void exportTranscript()}
          disabled={!exportDocument.text.trim()}
        />
        <span className="wp-sep" />
        <ActionIcon
          icon="eraser"
          label="Clear recording"
          onClick={() => ask("clear")}
          disabled={changeDisabled || isTextBusy || active.is_draft}
        />
      </LibraryHeader>
      <RecorderInfoBar
        active={active}
        audioRef={playback.audioRef}
        onPlayed={playback.onPlayed}
        onExportWav={() => void exportWav()}
      />

      <div className="wp-main">
        {sidebarOpen && (
          <LibrarySidebar
            mode="recorder"
            noun="recording"
            items={sessions}
            activeId={active?.id ?? null}
            durationOf={({ duration_ms }) => formatDuration(duration_ms)}
            statusOf={(session) => {
              if (snapshotWidget && session.id === snapshot?.session_id)
                return snapshotWidget;
              if (session.id === polishingId) return POLISHING;
              return session.id === active?.id
                ? widget
                : persistedRecorderStatus(session.status, session.is_draft);
            }}
            onOpen={(id) => {
              setError(null);
              void openSession(id);
            }}
            onRename={(item) => setDialog({ kind: "rename", ...item })}
            onDelete={(item) => setDialog({ kind: "delete", ...item })}
            onSelectMeeting={onSelectMeeting}
            onSelectStreaming={onSelectStreaming}
          />
        )}

        <RecorderTranscriptPanel
          active={active}
          transcriptParagraphs={transcriptParagraphs}
          partial={partial}
          effectiveError={effectiveError}
          ownsCapture={ownsCapture}
          polishBusy={polishBusy}
          editable={
            active?.status === "completed" &&
            !destructiveDisabled &&
            !startPending &&
            !activePolishing
          }
          edits={edits}
          containerRef={containerRef}
          onScroll={onScroll}
          playingId={playback.playingId}
          onPlayFrom={playback.playFrom}
          onRestoreOriginal={() => void restoreOriginal()}
          onEdit={edit}
          onSaveEdit={(segmentId, text) =>
            active && saveEdit(active.id, segmentId, text)
          }
          onRecover={() => void recover()}
          onRetryDelete={() => active && void remove(active.id)}
        />
      </div>

      <LibraryDialogs
        dialog={dialog}
        noun="recording"
        deleteWarning="This permanently removes the recording, its transcript, and its app-owned audio."
        clearWarning="Audio and all transcript text will be permanently removed. The empty recording will stay in the list."
        onClose={() => setDialog(null)}
        onRename={rename}
        onDelete={remove}
        onClear={clear}
      />
    </div>
  );
}
