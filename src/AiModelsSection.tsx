import { Icon } from "./Icon";
import { formatClock } from "./format";
import { useModelLibrary, type ModelTask } from "./useModelLibrary";
import { ConfirmDialog } from "./ConfirmDialog";

/** The setting that turns a kind of models off, for those that can be off. */
const OFF: Partial<Record<ModelTask, string>> = { diarization: "none" };

const STAGE_LABELS: Record<string, string> = {
  downloading: "Downloading...",
  verifying: "Verifying...",
};

const SECTION_TITLES: Record<ModelTask, { title: string; subtitle: string }> = {
  transcription: {
    title: "Transcription Models",
    subtitle:
      "One local ASR model is used by Transcription, Meeting, and Recorder.",
  },
  diarization: {
    title: "Speaker Diarization",
    subtitle: "Identify individual speakers in your recordings.",
  },
  llm: {
    title: "MFU Models",
    subtitle:
      "Choose the language model used for translation, MFU, and transcript polishing.",
  },
};

function formatSize(bytes: number): string {
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return `${gb.toFixed(1)} GB`;
  return `${Math.round(bytes / 1024 ** 2)} MB`;
}

export function AiModelsSection() {
  const {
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
  } = useModelLibrary();

  if (loadError) return <p role="alert">{loadError}</p>;
  if (!models) return <p>Loading…</p>;

  const tasks = (Object.keys(SECTION_TITLES) as ModelTask[]).filter((task) =>
    models.some((model) => model.task === task),
  );

  const downloadTarget = downloadModalId
    ? models.find((m) => m.id === downloadModalId)
    : undefined;
  const downloadState =
    downloadModalId && rowState[downloadModalId]?.kind === "downloading"
      ? rowState[downloadModalId]
      : undefined;

  const deleteTarget = confirmDeleteId
    ? models.find((m) => m.id === confirmDeleteId)
    : undefined;

  return (
    <div className="model-sections">
      {tasks.map((task) => {
        const heading = SECTION_TITLES[task];
        const off = OFF[task];
        return (
          <section className="model-section" key={task}>
            <div className="section-header">
              <h4 className="section-title">{heading.title}</h4>
              <p className="section-subtitle">{heading.subtitle}</p>
            </div>
            <ul
              className="model-list"
              role="radiogroup"
              aria-label={heading.title}
            >
              {off && (
                <li className="model-row">
                  <input
                    type="radio"
                    name={`${task}-model`}
                    aria-label="None"
                    checked={selection[task] === off}
                    onChange={() => handleSelect(task, off)}
                  />
                  <span className="model-label">None</span>
                  <span className="model-row-spacer" />
                </li>
              )}
              {models
                .filter((model) => model.task === task)
                .map((m) => {
                  const state = rowState[m.id];
                  const isDownloading = state?.kind === "downloading";
                  // The setting names a diarization model without its prefix.
                  const value =
                    task === "diarization"
                      ? m.id.slice(`${task}-`.length)
                      : m.id;
                  return (
                    <li key={m.id} className="model-row">
                      <input
                        type="radio"
                        name={`${task}-model`}
                        aria-label={m.label}
                        checked={m.downloaded && selection[task] === value}
                        disabled={!m.downloaded}
                        onChange={() => handleSelect(task, value)}
                      />
                      <span className="model-label">
                        {m.label}
                        {m.recommended && (
                          <span className="model-badge">Recommended</span>
                        )}
                      </span>
                      <span className="model-row-spacer" />
                      {state?.kind === "error" && (
                        <span className="model-row-error" role="alert">
                          {state.message}
                        </span>
                      )}
                      {/* Closing the modal dismisses only the modal, so the row
                        has to say what its spinner is still waiting for. */}
                      {isDownloading && (
                        <span className="model-row-status">
                          {state.stage === "downloading"
                            ? `${Math.round(state.fraction * 100)}%`
                            : STAGE_LABELS.verifying}
                        </span>
                      )}
                      <span className="model-size">
                        {formatSize(m.size_bytes)}
                      </span>
                      <span className="model-actions">
                        <span className="model-icon-slot">
                          {m.downloaded ? (
                            <span className="model-status model-status--ready">
                              <Icon name="check" size={16} />
                              <span className="sr-only">Ready</span>
                            </span>
                          ) : (
                            <button
                              type="button"
                              className="model-icon-btn model-icon-btn--accent"
                              aria-label={`Download ${m.label}`}
                              title={`Download ${m.label}`}
                              disabled={isDownloading}
                              onClick={() => handleDownload(m.id)}
                            >
                              <Icon
                                name={isDownloading ? "refresh-cw" : "download"}
                                size={16}
                                className={
                                  isDownloading ? "wp-spin" : undefined
                                }
                              />
                            </button>
                          )}
                        </span>
                        <button
                          type="button"
                          className="model-icon-btn model-icon-btn--danger"
                          aria-label={`Delete ${m.label}`}
                          title={`Delete ${m.label}`}
                          disabled={!m.downloaded}
                          onClick={() => setConfirmDeleteId(m.id)}
                        >
                          <Icon name="trash-2" size={16} />
                        </button>
                      </span>
                    </li>
                  );
                })}
            </ul>
            {selectErrors[task] && (
              <p className="model-row-error" role="alert">
                {selectErrors[task]}
              </p>
            )}
          </section>
        );
      })}

      {downloadTarget && downloadState && (
        <div className="modal-overlay">
          <div
            className="modal-panel download-modal"
            role="dialog"
            aria-modal="true"
            aria-label={`Download ${downloadTarget.label}`}
            onKeyDown={(event) => {
              if (event.key === "Tab") {
                event.preventDefault();
                event.currentTarget
                  .querySelector<HTMLElement>("button:not([disabled])")
                  ?.focus();
                return;
              }
              if (event.key === "Escape") {
                event.preventDefault();
                event.stopPropagation();
                setDownloadModalId(null);
              }
            }}
          >
            <div className="modal-header">
              <span className="modal-title">
                Download {downloadTarget.label}
              </span>
              <button
                type="button"
                className="model-icon-btn"
                aria-label="Close"
                title="Close"
                autoFocus
                onClick={() => setDownloadModalId(null)}
              >
                <Icon name="x" size={18} />
              </button>
            </div>
            <progress
              className="modal-progress"
              value={downloadState.fraction}
              max={1}
              aria-label={`Downloading ${downloadTarget.label}`}
            />
            <div className="modal-bottom">
              <span className="modal-status">
                <Icon name="refresh-cw" size={14} className="wp-spin" />
                {STAGE_LABELS[downloadState.stage]}
              </span>
              <span className="modal-timer">{formatClock(elapsed)}</span>
            </div>
          </div>
        </div>
      )}

      {deleteTarget && (
        <ConfirmDialog
          label={`Delete ${deleteTarget.label}`}
          title={`Delete ${deleteTarget.label}?`}
          description="This removes the downloaded model from disk. You can download it again later."
          confirmLabel="Delete"
          destructive
          onCancel={() => setConfirmDeleteId(null)}
          onConfirm={() => handleDelete(deleteTarget.id)}
        />
      )}
    </div>
  );
}
