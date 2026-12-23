// The AI-models section's library state and handlers: listing models, tracking
// download/delete progress, and the active model selections. Kept out of
// `AiModelsSection` so the row-rendering component stays presentation-only.

import { useCallback, useEffect, useMemo, useState } from "react";
import {
  deleteModel,
  downloadModel,
  getSettings,
  listTaskModels,
  onModelDownloadProgress,
  onModelsChanged,
  setSetting,
  type ModelDownloadStage,
  type TaskModel,
} from "./ipc";
import { useElapsedSeconds } from "./useElapsedSeconds";
import { useIpcListeners } from "./useIpcListeners";

export type ModelTask = "transcription" | "diarization" | "llm";

/** The value of `active_model.<task>`; null while it is unknown or not set. */
type Selection = Record<ModelTask, string | null>;

const NOTHING_SELECTED: Selection = {
  transcription: null,
  diarization: null,
  llm: null,
};

export type RowState =
  | { kind: "downloading"; fraction: number; stage: ModelDownloadStage }
  | { kind: "error"; message: string };

export interface ModelLibrary {
  models: TaskModel[] | null;
  loadError: string | null;
  rowState: Record<string, RowState>;
  downloadModalId: string | null;
  confirmDeleteId: string | null;
  elapsed: number;
  selection: Selection;
  selectErrors: Partial<Record<ModelTask, string>>;
  setDownloadModalId: (id: string | null) => void;
  setConfirmDeleteId: (id: string | null) => void;
  handleDownload: (id: string) => Promise<void>;
  handleSelect: (task: ModelTask, value: string) => Promise<void>;
  handleDelete: (id: string) => Promise<void>;
}

export function useModelLibrary(): ModelLibrary {
  const [models, setModels] = useState<TaskModel[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [rowState, setRowState] = useState<Record<string, RowState>>({});
  const [downloadModalId, setDownloadModalId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [selection, setSelection] = useState(NOTHING_SELECTED);
  const [selectErrors, setSelectErrors] = useState<
    Partial<Record<ModelTask, string>>
  >({});

  const loadSelection = useCallback(async () => {
    const settings = await getSettings();
    setSelection({
      transcription: settings.active_model_transcription ?? "transcription",
      diarization: settings.active_model_diarization ?? "none",
      llm: settings.active_model_llm ?? null,
    });
  }, []);
  const reload = useCallback(async () => {
    setModels(await listTaskModels());
    await loadSelection();
  }, [loadSelection]);
  const setRow = useCallback((id: string, row: RowState | null) => {
    setRowState((previous) => {
      const next = { ...previous };
      if (row) next[id] = row;
      else delete next[id];
      return next;
    });
  }, []);

  useEffect(() => {
    listTaskModels()
      .then(setModels)
      .catch((reason) => setLoadError(String(reason)));
    // Without the settings only the selection is unknown.
    loadSelection().catch(() => {});
  }, [loadSelection]);

  // A download goes on when Settings is closed, so its row follows the events
  // and not the call that started it.
  useIpcListeners(() => [
    () =>
      onModelDownloadProgress(({ id, fraction, stage }) =>
        setRow(id, { kind: "downloading", fraction, stage }),
      ),
    () =>
      onModelsChanged(({ id, error }) => {
        setRow(id, error === null ? null : { kind: "error", message: error });
        reload().catch((reason) => setLoadError(String(reason)));
      }),
  ]);

  // Modal auto-closes once the download it tracks is no longer in progress
  // (finished or failed) — the row status updates the same way either way.
  useEffect(() => {
    if (downloadModalId && rowState[downloadModalId]?.kind !== "downloading") {
      setDownloadModalId(null);
    }
  }, [downloadModalId, rowState]);

  const openedAt = useMemo(
    () => (downloadModalId ? Date.now() : null),
    [downloadModalId],
  );
  const elapsed = useElapsedSeconds(openedAt);

  async function handleDownload(id: string) {
    setDownloadModalId(id);
    setRow(id, { kind: "downloading", fraction: 0, stage: "downloading" });
    try {
      await downloadModel(id);
    } catch {
      // The end of a download arrives as an event.
    }
  }

  async function handleSelect(task: ModelTask, value: string) {
    const previous = selection[task];
    const select = (selected: string | null) =>
      setSelection((current) => ({ ...current, [task]: selected }));
    const report = (error?: string) =>
      setSelectErrors((current) => ({ ...current, [task]: error }));
    report();
    select(value);
    try {
      await setSetting(`active_model.${task}`, value);
    } catch (reason) {
      select(previous);
      report(String(reason));
    }
  }

  async function handleDelete(id: string) {
    setConfirmDeleteId(null);
    try {
      await deleteModel(id);
    } catch (e) {
      setRow(id, { kind: "error", message: String(e) });
    }
    // The backend takes back the selection of a deleted model, also when only
    // some of its files could be removed.
    await reload().catch((reason) => setLoadError(String(reason)));
  }

  return {
    models,
    loadError,
    rowState,
    downloadModalId,
    confirmDeleteId,
    elapsed,
    selection,
    selectErrors,
    setDownloadModalId,
    setConfirmDeleteId,
    handleDownload,
    handleSelect,
    handleDelete,
  };
}
