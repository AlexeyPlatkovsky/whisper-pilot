import { useCallback, useEffect, useState } from "react";
import { getSettings, listTaskModels, onModelsChanged } from "./ipc";
import { useIpcListeners } from "./useIpcListeners";

/** Whether the selected model of each kind is on disk; null while unknown. */
export interface ModelAvailability {
  transcription: boolean | null;
  llm: boolean | null;
  diarization: boolean | null;
}

const UNKNOWN = { transcription: null, llm: null, diarization: null };
const NONE = { transcription: false, llm: false, diarization: false };

/** Follows downloads as they end, and the selection when Settings closes. */
export function useModelAvailability(settingsOpen: boolean): ModelAvailability {
  const [availability, setAvailability] = useState<ModelAvailability>(UNKNOWN);

  const refresh = useCallback(async () => {
    try {
      const [models, settings] = await Promise.all([
        listTaskModels(),
        getSettings(),
      ]);
      const isReady = (id: string | undefined) =>
        models.some((model) => model.id === id && model.downloaded);
      setAvailability({
        transcription: isReady(
          settings.active_model_transcription ?? "transcription",
        ),
        llm: isReady(settings.active_model_llm),
        diarization: isReady(
          `diarization-${settings.active_model_diarization}`,
        ),
      });
    } catch {
      setAvailability(NONE);
    }
  }, []);

  useEffect(() => {
    if (!settingsOpen) void refresh();
  }, [refresh, settingsOpen]);
  useIpcListeners(() => [() => onModelsChanged(() => void refresh())]);

  return availability;
}
