import { EditableText } from "./EditableText";
import { FindBar } from "./FindBar";
import { Icon } from "./Icon";
import {
  Fragment,
  useMemo,
  type ChangeEvent,
  type RefObject,
  type UIEvent,
} from "react";
import { ToggleSwitch } from "./ToggleSwitch";
import { computeWordDiff, mergeSpans } from "./diff";
import {
  formatClockTime,
  plainTranscript,
  windowText,
  windowTranslationDisplay,
} from "./streamingText";
import type {
  StreamingTranslationTargetLanguage,
  StreamingWindow,
} from "./ipc";
import { STREAMING_TARGET_LANGUAGE_NAMES } from "./export";
import type { StreamingScreen } from "./useStreamingScreen";

const LOCKED_REASON =
  "Meeting controls are unavailable while capture is active.";

function translationBlocker(
  isLocked: boolean,
  screen: StreamingScreen,
): string | undefined {
  if (isLocked) return LOCKED_REASON;
  if (!screen.translation.llmModelReady)
    return "Live Translation needs a downloaded language model.";
  if (screen.state.prettified !== null)
    return "Turn off Prettify to use Live Translation.";
  if (screen.proposal !== null)
    return "Finish or cancel the Prettify review to use Live Translation.";
}

export function StreamingTranscriptPanel({
  screen,
  paragraphs,
  isLive,
  isLocked,
  canEdit,
  canUseLlm,
  containerRef,
  onScroll,
  mfuPanelVisible,
  onToggleMfuPanel,
}: {
  screen: StreamingScreen;
  paragraphs: StreamingWindow[][];
  /** The open meeting is being captured right now. */
  isLive: boolean;
  isLocked: boolean;
  /** Phrases can be corrected in the plain view of a meeting at rest. */
  canEdit: boolean;
  canUseLlm: boolean;
  containerRef: RefObject<HTMLDivElement | null>;
  onScroll: (event: UIEvent<HTMLDivElement>) => void;
  mfuPanelVisible: boolean;
  onToggleMfuPanel: (next: boolean) => void;
}) {
  const { id, windows, error, work } = screen.state;
  const { proposal } = screen;
  // Its answer must not end another model job.
  const isAnswerDisabled = isLocked || work !== null;
  // The live transcript shows what is being said right now.
  const prettified = isLive ? null : screen.state.prettified;
  const partial = isLive ? screen.state.partial.trim() : "";
  const {
    translationEnabled,
    targetLanguage,
    translations,
    translationSelectionColumn,
    setTranslationSelectionColumn,
  } = screen.translation;
  const blocker = translationBlocker(isLocked, screen);
  const isPlain = !proposal && prettified === null && !translationEnabled;
  return (
    <div className="wp-transcript-panel wp-transcript-panel--streaming">
      <div
        className={
          isLocked
            ? "wp-transcript-header wp-transcript-header--locked"
            : "wp-transcript-header"
        }
      >
        <div className="wp-transcript-title-group">
          <h2 className="wp-transcript-title">Live Transcript</h2>
          {isPlain && canEdit && windows.length > 0 && (
            <span className="wp-transcript-meta">Editable</span>
          )}
        </div>
        <div className="wp-translation-control">
          <Icon name="languages" size={15} />
          <ToggleSwitch
            checked={translationEnabled}
            onChange={screen.translation.handleToggleTranslation}
            label="Live Translation"
            disabled={blocker !== undefined}
            disabledReason={blocker}
          />
          <select
            className="wp-translation-lang-select"
            aria-label="Live Translation target language"
            value={targetLanguage}
            disabled={translationEnabled || isLocked}
            title={
              isLocked
                ? LOCKED_REASON
                : translationEnabled
                  ? "Turn off Live Translation to change the target language."
                  : "Target language"
            }
            onChange={(event: ChangeEvent<HTMLSelectElement>) =>
              screen.translation.handleTargetLanguageChange(
                event.target.value as StreamingTranslationTargetLanguage,
              )
            }
          >
            <option value="en">English</option>
            <option value="ru">Русский</option>
          </select>
        </div>
        <div className="wp-transcript-actions">
          {proposal && (
            <>
              <button
                type="button"
                className="wp-icon-btn"
                aria-label="Accept Prettify"
                title="Accept"
                onClick={() => void screen.acceptPrettify()}
                disabled={isAnswerDisabled}
              >
                <Icon name="check" size={15} className="wp-tone--finished" />
              </button>
              <button
                type="button"
                className="wp-icon-btn"
                aria-label="Cancel Prettify"
                title="Cancel"
                onClick={screen.cancelPrettify}
                disabled={isAnswerDisabled}
              >
                <Icon name="x" size={15} />
              </button>
            </>
          )}
          {!proposal && prettified !== null && (
            <button
              type="button"
              className="wp-icon-btn"
              aria-label="Cancel Prettify"
              title="Revert to original transcript"
              onClick={() => void screen.revertPrettify()}
              disabled={isAnswerDisabled}
            >
              <Icon name="x" size={15} />
            </button>
          )}
          <button
            type="button"
            className="wp-icon-btn wp-icon-btn--accent"
            aria-label="Prettify transcript"
            title={
              translationEnabled
                ? "Turn off Live Translation to use Prettify."
                : "Prettify transcript"
            }
            onClick={() => void screen.prettify()}
            disabled={!canUseLlm || proposal !== null || translationEnabled}
          >
            <Icon name="wand-sparkles" size={15} />
          </button>
          <span className="wp-sep" />
          <span className="wp-mfu-toggle-label">MFU</span>
          <ToggleSwitch
            checked={mfuPanelVisible}
            onChange={onToggleMfuPanel}
            label="MFU panel"
          />
        </div>
      </div>
      <div className="wp-separator" />
      <FindBar container={containerRef} itemId={screen.state.id} />
      <div
        ref={containerRef}
        className="wp-transcript-content wp-transcript-content--inset"
        data-selection-column={translationSelectionColumn ?? undefined}
        onPointerDownCapture={(event) => {
          const target =
            event.target instanceof Element
              ? event.target.closest<HTMLElement>(
                  ".wp-translation-col--source, .wp-translation-col--target",
                )
              : null;
          if (!target) {
            setTranslationSelectionColumn(null);
          } else if (target.classList.contains("wp-translation-col--source")) {
            setTranslationSelectionColumn("source");
          } else {
            setTranslationSelectionColumn("target");
          }
        }}
        onScroll={onScroll}
      >
        {error && (
          <div className="wp-notice wp-notice--error" role="alert">
            {error}
          </div>
        )}
        {windows.length === 0 && !partial ? (
          <div className="wp-empty">
            <p>
              {isLive
                ? "Listening…"
                : "Start a meeting, or open one from the list."}
            </p>
          </div>
        ) : proposal ? (
          <div className="streaming-transcript-text">
            <PrettifyDiff {...proposal} />
          </div>
        ) : prettified !== null ? (
          <div className="streaming-transcript-text">{prettified}</div>
        ) : translationEnabled ? (
          <div
            className="wp-translation-grid"
            data-selection-column={translationSelectionColumn ?? undefined}
          >
            <div className="wp-translation-columns wp-translation-columns--header">
              <div className="wp-translation-col wp-translation-col--source">
                <span className="wp-translation-col-label">
                  ORIGINAL · AUTO-DETECTED
                </span>
              </div>
              <div className="wp-translation-col-divider" />
              <div className="wp-translation-col wp-translation-col--target">
                <span className="wp-translation-col-label">
                  {STREAMING_TARGET_LANGUAGE_NAMES[
                    targetLanguage
                  ].toUpperCase()}
                </span>
              </div>
            </div>
            {paragraphs.map((paragraph: StreamingWindow[]) => {
              const key = paragraph[0].window_index;
              const sourceText = plainTranscript(paragraph);
              const lastWindow = paragraph[paragraph.length - 1];
              // WP-103: retry stays a single paragraph-level affordance
              // — shown whenever at least one of this paragraph's
              // windows is currently failed (with its stored source
              // text still matching, i.e. not stale).
              const hasFailedWindow = paragraph.some((w: StreamingWindow) => {
                const entry = translations.get(w.window_index);
                return (
                  entry !== undefined &&
                  entry.sourceText === windowText(w) &&
                  entry.status === "failed"
                );
              });
              return (
                <div
                  key={key}
                  className="wp-translation-columns wp-translation-row"
                >
                  <div className="wp-translation-col wp-translation-col--source">
                    <div className="wp-translation-meta">
                      <span className="wp-translation-timestamp">
                        {formatClockTime(paragraph[0].start_ms)}–
                        {formatClockTime(lastWindow.end_ms)}
                      </span>
                      <span className="wp-translation-lang-tag">
                        {paragraph[0].language.toUpperCase()}
                      </span>
                    </div>
                    <p className="wp-translation-text">{sourceText}</p>
                  </div>
                  <div className="wp-translation-col-divider" />
                  <div className="wp-translation-col wp-translation-col--target">
                    <div className="wp-translation-meta">
                      <span className="wp-translation-lang-tag">
                        {targetLanguage.toUpperCase()}
                      </span>
                    </div>
                    {/* WP-103: each window renders its own slice —
                          real text once done/mirrored, an inline
                          placeholder otherwise — so a paragraph with a
                          still-in-flight trailing window shows real text
                          for its finished windows and a placeholder only
                          for that tail, not a blank/all-placeholder
                          cell. */}
                    <p className="wp-translation-text">
                      {paragraph.map((w: StreamingWindow, i: number) => {
                        const display = windowTranslationDisplay(
                          w,
                          translations.get(w.window_index),
                        );
                        return (
                          <span key={w.window_index}>
                            {display.kind === "text" ? (
                              <span
                                className={
                                  display.mirrored
                                    ? "wp-translation-text--mirrored"
                                    : undefined
                                }
                              >
                                {display.text}
                              </span>
                            ) : display.kind === "translating" ? (
                              <span className="wp-translation-translating">
                                <Icon
                                  name="loader"
                                  size={13}
                                  className="wp-spin"
                                />
                                <span>Translating…</span>
                              </span>
                            ) : display.kind === "failed" ? (
                              <span>Translation failed</span>
                            ) : display.kind === "unavailable" ? (
                              <span className="wp-translation-unavailable">
                                [unavailable]
                              </span>
                            ) : (
                              <span className="wp-translation-pending">
                                Pending…
                              </span>
                            )}
                            {i < paragraph.length - 1 ? " " : ""}
                          </span>
                        );
                      })}
                    </p>
                    {hasFailedWindow && (
                      <button
                        type="button"
                        className="wp-translation-retry"
                        onClick={() =>
                          screen.translation.handleRetryTranslation(paragraph)
                        }
                      >
                        <Icon name="rotate-ccw" size={13} />
                        Translation failed · Retry
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        ) : (
          <div className="streaming-transcript-text">
            {paragraphs.map((paragraph: StreamingWindow[]) => (
              <p
                key={paragraph[0].window_index}
                className="streaming-paragraph"
              >
                {paragraph.map((w: StreamingWindow) => {
                  const time = `${formatClockTime(w.start_ms)}–${formatClockTime(w.end_ms)}`;
                  const title = `${time} (${w.language})`;
                  return (
                    <Fragment key={w.window_index}>
                      {w.outcome_ok ? (
                        <EditableText
                          text={w.text}
                          label={`Phrase at ${time}`}
                          title={title}
                          editable={canEdit}
                          onCommit={(text) =>
                            id !== null && screen.editWindow(id, w, text)
                          }
                        />
                      ) : (
                        <span
                          className="streaming-window streaming-window--failed"
                          title={title}
                        >
                          [unavailable]
                        </span>
                      )}{" "}
                    </Fragment>
                  );
                })}
              </p>
            ))}
          </div>
        )}
        {partial &&
          (translationEnabled ? (
            <div className="wp-translation-columns wp-translation-row wp-translation-row--partial">
              <div className="wp-translation-col wp-translation-col--source">
                <p className="wp-streaming-partial" role="status">
                  <em className="wp-streaming-partial-unstable">{partial}</em>
                </p>
              </div>
              <div className="wp-translation-col-divider" />
              <div className="wp-translation-col wp-translation-col--target">
                <p className="wp-streaming-partial wp-streaming-partial--translation">
                  <em className="wp-translation-pending">
                    Waiting for final transcript…
                  </em>
                </p>
              </div>
            </div>
          ) : (
            <p className="wp-streaming-partial" role="status">
              <em className="wp-streaming-partial-unstable">{partial}</em>
            </p>
          ))}
        {isLive && (
          <div className="wp-streaming-autoscroll-tail" aria-hidden="true" />
        )}
      </div>
    </div>
  );
}

function PrettifyDiff({
  original,
  cleaned,
}: {
  original: string;
  cleaned: string;
}) {
  // The panel re-renders every second while the timer runs.
  const spans = useMemo(
    () => mergeSpans(computeWordDiff(original, cleaned)),
    [original, cleaned],
  );
  // <del>/<ins> so a screen reader announces the change, not just the
  // strikethrough and color a sighted user sees.
  return spans.map((span, index) => {
    if (span.type === "del") {
      return (
        <del key={index} className="diff-del">
          {span.text}
        </del>
      );
    }
    if (span.type === "add") {
      return (
        <ins key={index} className="diff-add">
          {span.text}
        </ins>
      );
    }
    return <span key={index}>{span.text}</span>;
  });
}
