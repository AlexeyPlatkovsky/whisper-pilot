import type {
  Segment,
  StreamingTranslationTargetLanguage,
  StreamingWindow,
} from "./ipc";
import { saveTextDialog } from "./ipc";
import { formatTime } from "./format";
import type { MfuText } from "./MfuPanel";
import {
  paragraphTranslatedText,
  plainTranscript,
  type TranslationEntry,
} from "./streamingText";
import { subtitles, type Cue } from "./subtitles";

/** The formats offered in Settings, for all three modes. */
export const EXPORT_FILE_TYPES = [
  { value: "plain_text", label: "Plain text (.txt)", extension: "txt" },
  { value: "markdown", label: "Markdown (.md)", extension: "md" },
  { value: "srt", label: "Subtitles (.srt)", extension: "srt" },
  { value: "vtt", label: "Web subtitles (.vtt)", extension: "vtt" },
] as const;

export type ExportFileType = (typeof EXPORT_FILE_TYPES)[number]["value"];

export interface ExportDocument {
  title: string;
  /** The transcript as the screen shows it. */
  text: string;
  mfu?: MfuText | null;
  /** The transcript with its times; subtitles are made of it. */
  cues: Cue[];
}

const MFU_SECTIONS: { heading: string; field: keyof MfuText }[] = [
  { heading: "Summary", field: "summary" },
  { heading: "Decisions", field: "decisions" },
  { heading: "Action Items", field: "action_items" },
  { heading: "Open Questions", field: "open_questions" },
  { heading: "Participants", field: "participants" },
];

function markdown({ title, text, mfu }: ExportDocument): string {
  const sections = MFU_SECTIONS.flatMap(({ heading, field }) =>
    mfu?.[field] ? [`### ${heading}`, mfu[field]] : [],
  );
  const followUp = sections.length > 0 ? ["## MFU", ...sections] : [];
  return `${[`# ${title}`, text, ...followUp].join("\n\n")}\n`;
}

export function exportContent(
  type: ExportFileType,
  document: ExportDocument,
): string {
  switch (type) {
    case "plain_text":
      return document.text;
    case "markdown":
      return markdown(document);
    case "srt":
    case "vtt":
      return subtitles(type, document.cues);
  }
}

/** The clipboard takes the text to read: subtitles are only useful in a file. */
export function copyContent(
  type: ExportFileType,
  document: ExportDocument,
): string {
  const isSubtitles = type === "srt" || type === "vtt";
  return exportContent(isSubtitles ? "plain_text" : type, document);
}

export function exportFileName(title: string, type: ExportFileType): string {
  // Everything that a file name cannot hold; letters of any language stay.
  const name = title
    .replace(/[\\/:*?"<>|\p{Cc}]+/gu, " ")
    .replace(/\s+/g, " ")
    .replace(/^[. ]+|[. ]+$/g, "");
  const { extension } = EXPORT_FILE_TYPES.find((item) => item.value === type)!;
  return `${name || "transcript"}.${extension}`;
}

export function saveExport(
  type: ExportFileType,
  document: ExportDocument,
  name = document.title,
): Promise<string | null> {
  return saveTextDialog(
    exportContent(type, document),
    exportFileName(name, type),
  );
}

/** A Transcription's text: a line for each block, with its speaker. */
export function transcriptionText(
  type: ExportFileType,
  segments: Segment[],
  speakerLabel: (id: number) => string,
): string {
  const isMarkdown = type === "markdown";
  return segments
    .map(({ start_ms, text, speaker_id }) => {
      const time = `[${formatTime(start_ms)}]`;
      if (speaker_id === undefined)
        return isMarkdown ? `${time} ${text}` : text;
      const speaker = speakerLabel(speaker_id);
      return isMarkdown
        ? `**${speaker}** ${time}: ${text}`
        : `${speaker}: ${text}`;
    })
    .join(isMarkdown ? "\n\n" : "\n");
}

/** Display names for the translation target languages — the single source
 * for the Streaming select, the split grid's target-column header, and the
 * exported block labels. */
export const STREAMING_TARGET_LANGUAGE_NAMES: Record<
  StreamingTranslationTargetLanguage,
  string
> = {
  en: "English",
  ru: "Русский",
};

/** A Meeting's text: paragraphs as on the screen, or, while Live Translation
 * is on, each one followed by its translation. */
export function meetingText(
  paragraphs: StreamingWindow[][],
  translation: {
    entries: Map<number, TranslationEntry>;
    language: StreamingTranslationTargetLanguage;
  } | null,
): string {
  return paragraphs
    .map((windows) => {
      const original = plainTranscript(windows);
      if (!translation) return original;
      const { entries, language } = translation;
      const translated = paragraphTranslatedText(windows, entries);
      const name = STREAMING_TARGET_LANGUAGE_NAMES[language];
      return `Original:\n${original}\n\n${name}:\n${translated}`;
    })
    .filter(Boolean)
    .join("\n\n");
}
