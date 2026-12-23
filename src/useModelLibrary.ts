// The AI-models section's library state and handlers: listing models, tracking
// download/delete progress, and the active model selections. Kept out of
// `AiModelsSection` so the row-rendering component stays presentation-only.

import { useCallback, useEffect, useState } from "react";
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
import { useIpcListeners } from "./useIpcListeners";

const NONE_DIARIZATION_MODEL = "none";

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
  diarizationModel: string | null;
  diarizationSelectError: string | null;
  llmModel: string | null;
  llmSelectError: string | null;
  transcriptionModel: string;
  transcriptionSelectError: string | null;
  setDownloadModalId: (id: string | null) => void;
  setConfirmDeleteId: (id: string | null) => void;
  handleDownload: (id: string) => Promise<void>;
  handleSelectDiarizationModel: (value: string) => Promise<void>;
  handleSelectLlmModel: (value: string) => Promise<void>;
  handleSelectTranscriptionModel: (value: string) => Promise<void>;
  handleDelete: (id: string) => Promise<void>;
}

export function useModelLibrary(): ModelLibrary {
  const [models, setModels] = useState<TaskModel[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [rowState, setRowState] = useState<Record<string, RowState>>({});
  const [downloadModalId, setDownloadModalId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [elapsed, setElapsed] = useState(0);
  const [diarizationModel, setDiarizationModel] = useState<string | null>(null);
  const [diarizationSelectError, setDiarizationSelectError] = useState<
    string | null
  >(null);
  const [llmModel, setLlmModel] = useState<string | null>(null);
  const [llmSelectError, setLlmSelectError] = useState<string | null>(null);
  const [transcriptionModel, setTranscriptionModel] = useState("transcription");
  const [transcriptionSelectError, setTranscriptionSelectError] = useState<
    string | null
  >(null);

  const loadSelection = useCallback(async () => {
    const settings = await getSettings();
    setDiarizationModel(
      settings.active_model_diarization ?? NONE_DIARIZATION_MODEL,
    );
    setLlmModel(settings.active_model_llm ?? null);
    setTranscriptionModel(
      settings.active_model_transcription ?? "transcription",
    );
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

  useEffect(() => {
    if (!downloadModalId) return;
    setElapsed(0);
    const id = setInterval(() => setElapsed((e) => e + 1), 1000);
    return () => clearInterval(id);
  }, [downloadModalId]);

  async function handleDownload(id: string) {
    setDownloadModalId(id);
    setRow(id, { kind: "downloading", fraction: 0, stage: "downloading" });
    try {
      await downloadModel(id);
    } catch {
      // The end of a download arrives as an event.
    }
  }

  async function handleSelectDiarizationModel(value: string) {
    const previous = diarizationModel;
    setDiarizationSelectError(null);
    setDiarizationModel(value);
    try {
      await setSetting("active_model.diarization", value);
    } catch (e) {
      setDiarizationModel(previous);
      setDiarizationSelectError(String(e));
    }
  }

  async function handleSelectLlmModel(value: string) {
    const previous = llmModel;
    setLlmSelectError(null);
    setLlmModel(value);
    try {
      await setSetting("active_model.llm", value);
    } catch (e) {
      setLlmModel(previous);
      setLlmSelectError(String(e));
    }
  }

  async function handleSelectTranscriptionModel(value: string) {
    const previous = transcriptionModel;
    setTranscriptionSelectError(null);
    setTranscriptionModel(value);
    try {
      await setSetting("active_model.transcription", value);
    } catch (e) {
      setTranscriptionModel(previous);
      setTranscriptionSelectError(String(e));
    }
  }

  async function handleDelete(id: string) {
    setConfirmDeleteId(null);
    try {
      await deleteModel(id);
      // The backend takes back the selection of a deleted model.
      await reload();
    } catch (e) {
      setRow(id, { kind: "error", message: String(e) });
    }
  }

  return {
    models,
    loadError,
    rowState,
    downloadModalId,
    confirmDeleteId,
    elapsed,
    diarizationModel,
    diarizationSelectError,
    llmModel,
    llmSelectError,
    transcriptionModel,
    transcriptionSelectError,
    setDownloadModalId,
    setConfirmDeleteId,
    handleDownload,
    handleSelectDiarizationModel,
    handleSelectLlmModel,
    handleSelectTranscriptionModel,
    handleDelete,
  };
}
