import { describe, expect, it, vi } from "vitest";
import {
  copyContent,
  exportContent,
  exportFileName,
  meetingText,
  transcriptionText,
  type ExportDocument,
} from "./export";
import type {
  Segment,
  StreamingTranslationTargetLanguage,
  StreamingWindow,
} from "./ipc";
import {
  TRANSLATION_FAILED_PLACEHOLDER,
  TRANSLATION_PLACEHOLDER,
  type TranslationEntry,
} from "./streamingText";

vi.mock("./ipc", () => ({ saveTextDialog: vi.fn() }));

const SEGMENTS: Segment[] = [
  { start_ms: 0, end_ms: 1_000, text: "Hello" },
  { start_ms: 65_000, end_ms: 70_000, text: "there", speaker_id: 2 },
];

const DOCUMENT: ExportDocument = {
  title: "Standup",
  text: "Hello there",
  mfu: {
    summary: "Summary text",
    decisions: "",
    action_items: "Do the thing",
    open_questions: "",
    participants: "Alice",
  },
  cues: [{ start_ms: 0, end_ms: 1_000, text: "Hello there" }],
};

const label = (id: number) => `Speaker ${id + 1}`;

describe("transcriptionText", () => {
  it("names the speaker of each line and adds times in Markdown", () => {
    expect(transcriptionText("plain_text", SEGMENTS, label)).toBe(
      "Hello\nSpeaker 3: there",
    );
    expect(transcriptionText("markdown", SEGMENTS, label)).toBe(
      "[0:00] Hello\n\n**Speaker 3** [1:05]: there",
    );
  });
});

describe("exportContent", () => {
  it("writes the text alone, or a Markdown document with the filled MFU sections", () => {
    expect(exportContent("plain_text", DOCUMENT)).toBe("Hello there");
    expect(exportContent("markdown", DOCUMENT)).toBe(
      "# Standup\n\nHello there\n\n## MFU\n\n### Summary\n\nSummary text\n\n### Action Items\n\nDo the thing\n\n### Participants\n\nAlice\n",
    );
    expect(exportContent("markdown", { ...DOCUMENT, mfu: null })).toBe(
      "# Standup\n\nHello there\n",
    );
  });

  it("writes subtitles to a file and never to the clipboard", () => {
    expect(exportContent("srt", DOCUMENT)).toContain("-->");
    expect(copyContent("srt", DOCUMENT)).toBe("Hello there");
    expect(copyContent("vtt", DOCUMENT)).toBe("Hello there");
    expect(copyContent("markdown", DOCUMENT)).toContain("# Standup");
  });
});

describe("exportFileName", () => {
  it.each([
    ["Созвон с командой", "markdown", "Созвон с командой.md"],
    ["Q3: plan / fact?", "plain_text", "Q3 plan fact.txt"],
    ["..", "srt", "transcript.srt"],
    ["v1.2", "vtt", "v1.2.vtt"],
  ] as const)("%s as %s", (title, type, expected) => {
    expect(exportFileName(title, type)).toBe(expected);
  });
});

// WP-94/WP-103: Streaming Copy/Export paired original+translation rendering
// — a pure renderer decoupled from StreamingView's component state so it's
// unit-testable without rendering. Wiring coverage (Copy button, Export,
// same-render-path guarantee) lives in StreamingView.pairedExport.test.tsx.
// WP-103 moved translation from one entry per paragraph to one entry per
// *window* — a paragraph here is just its own windows, and
// `meetingText` derives both the original and translated text by
// mapping each window through its own entry.

function win(
  windowIndex: number,
  text: string,
  opts: { language?: string; outcomeOk?: boolean } = {},
): StreamingWindow {
  const { language = "en", outcomeOk = true } = opts;
  return {
    window_index: windowIndex,
    start_ms: windowIndex * 1000,
    end_ms: windowIndex * 1000 + 900,
    text,
    language,
    outcome_ok: outcomeOk,
  };
}

function entry(
  status: TranslationEntry["status"],
  sourceText: string,
  translatedText?: string,
): TranslationEntry {
  return { status, sourceText, translatedText };
}

function renderStreamingPaired(
  paragraphs: StreamingWindow[][],
  entries: Map<number, TranslationEntry>,
  language: StreamingTranslationTargetLanguage,
) {
  return meetingText(paragraphs, { entries, language });
}

describe("meetingText with a translation", () => {
  it("@WP-94-happy-paired-export: pairs each paragraph's original with its translation, in screen order, labelled by source side and target language", () => {
    const paragraphs = [[win(0, "Привет всем.")], [win(6, "Вторая часть.")]];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("done", "Привет всем.", "Hello everyone.")],
      [6, entry("done", "Вторая часть.", "Second part.")],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toBe(
      [
        "Original:",
        "Привет всем.",
        "",
        "English:",
        "Hello everyone.",
        "",
        "Original:",
        "Вторая часть.",
        "",
        "English:",
        "Second part.",
      ].join("\n"),
    );
  });

  it("labels the translated side with the target language's display name (Russian)", () => {
    const paragraphs = [[win(0, "Hello.")]];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("done", "Hello.", "Привет.")],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "ru");

    expect(text).toContain("Русский:");
    expect(text).toContain("Привет.");
  });

  // EP: every not-yet-translated class (never attempted, in flight, or
  // stale) collapses to the same "not translated" placeholder rather than
  // being omitted or left blank. A *failed* window is deliberately excluded
  // from this group — see the dedicated failed-placeholder test below — and
  // a *mirrored* window is excluded too, since it isn't a placeholder case
  // at all — see @WP-94-mirrored.
  it.each([
    ["missing entry entirely", undefined],
    ["pending", entry("pending", "Same text.")],
    ["translating", entry("translating", "Same text.")],
  ] as const)(
    "@WP-94-placeholder: emits the not-translated placeholder for %s",
    (_label, maybeEntry) => {
      const paragraphs = [[win(0, "Same text.")]];
      const translations = new Map<number, TranslationEntry>();
      if (maybeEntry) translations.set(0, maybeEntry);

      const text = renderStreamingPaired(paragraphs, translations, "en");

      expect(text).toBe(
        [
          "Original:",
          "Same text.",
          "",
          "English:",
          TRANSLATION_PLACEHOLDER,
        ].join("\n"),
      );
    },
  );

  // A failed translation was attempted and errored — categorically different
  // from "hasn't happened yet". Reusing the not-yet-translated wording would
  // read to a user as "still waiting", inviting them to expect it to resolve
  // on its own, when in fact (per StreamingView's reconciliation) retry is
  // manual only. A distinct wording is the least-misleading choice.
  it("@WP-94-placeholder-failed: emits a distinct failed-translation placeholder, not the not-yet-translated wording", () => {
    const paragraphs = [[win(0, "Same text.")]];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("failed", "Same text.")],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toBe(
      [
        "Original:",
        "Same text.",
        "",
        "English:",
        TRANSLATION_FAILED_PLACEHOLDER,
      ].join("\n"),
    );
    expect(TRANSLATION_FAILED_PLACEHOLDER).not.toBe(TRANSLATION_PLACEHOLDER);
  });

  it("exports a failed ASR window as unavailable on both paired sides", () => {
    const paragraphs = [[win(0, "ignored", { outcomeOk: false })]];

    const text = renderStreamingPaired(paragraphs, new Map(), "en");

    expect(text).toBe(
      ["Original:", "[unavailable]", "", "English:", "[unavailable]"].join(
        "\n",
      ),
    );
  });

  // A mirrored window is not a failure at all: its own language already
  // matches the target, so no model call was made by design and the
  // on-screen right cell shows the window's own text in a muted style.
  // Copy/Export reproduce what the screen shows, so the exported right cell
  // must carry that same text verbatim rather than a placeholder.
  it("@WP-94-mirrored: exports a mirrored window's own text verbatim — the same text the on-screen muted cell shows — not a placeholder", () => {
    const paragraphs = [[win(0, "Same text.")]];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("mirrored", "Same text.", "Same text.")],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toBe(
      ["Original:", "Same text.", "", "English:", "Same text."].join("\n"),
    );
  });

  it("@WP-94-mirrored-fallback: falls back to the window's current source text for a mirrored entry with no stored translatedText", () => {
    const paragraphs = [[win(0, "Same text.")]];
    const translations = new Map<number, TranslationEntry>([
      [0, { status: "mirrored", sourceText: "Same text." }],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toBe(
      ["Original:", "Same text.", "", "English:", "Same text."].join("\n"),
    );
  });

  it("@WP-94-mirrored-stale: a mirrored entry whose stored source text no longer matches the window's current text falls back to the not-translated placeholder", () => {
    const paragraphs = [[win(0, "Current text.")]];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("mirrored", "Old text.", "Old text.")],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toBe(
      [
        "Original:",
        "Current text.",
        "",
        "English:",
        TRANSLATION_PLACEHOLDER,
      ].join("\n"),
    );
  });

  it("@WP-94-stale: emits the not-translated placeholder when the stored entry's source text no longer matches the window's current text", () => {
    const paragraphs = [[win(0, "Current text.")]];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("done", "Old text.", "Translated old text.")],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toContain(TRANSLATION_PLACEHOLDER);
    expect(text).not.toContain("Translated old text.");
  });

  it("@WP-94-partial: leaves other paragraphs' translations intact when only one paragraph lacks a translation", () => {
    const paragraphs = [
      [win(0, "First.")],
      [win(6, "Second.")],
      [win(12, "Third.")],
    ];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("done", "First.", "First (en).")],
      [12, entry("done", "Third.", "Third (en).")],
      // window 6 has no entry at all.
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toContain("First (en).");
    expect(text).toContain("Third (en).");
    expect(text).toContain(TRANSLATION_PLACEHOLDER);
  });

  // WP-103: the defining new behavior — a paragraph is several windows, and
  // each contributes its own slice to the translated block. A paragraph
  // whose earlier windows are already translated and whose trailing window
  // is still in flight must show real text for the finished windows and a
  // placeholder only for the unfinished tail, not a blank/all-placeholder
  // cell.
  it("@WP-103-mixed-paragraph: a paragraph with some windows done and others still pending shows real text for the finished windows and a placeholder for the rest", () => {
    const paragraphs = [[win(5, "Five."), win(6, "Six."), win(7, "Seven.")]];
    const translations = new Map<number, TranslationEntry>([
      [5, entry("done", "Five.", "Five (en).")],
      [6, entry("done", "Six.", "Six (en).")],
      // window 7 has no entry yet — still in flight.
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text).toBe(
      [
        "Original:",
        "Five. Six. Seven.",
        "",
        "English:",
        `Five (en). Six (en). ${TRANSLATION_PLACEHOLDER}`,
      ].join("\n"),
    );
  });

  // WP-103: a paragraph mixing an already-target-language (mirrored) window
  // with a genuinely translated one must render both correctly — not the
  // old all-or-nothing paragraph-level mirror check.
  it("@WP-103-mixed-mirrored: a paragraph mixing a mirrored window and a translated window renders both correctly", () => {
    const paragraphs = [
      [win(0, "Привет.", { language: "ru" }), win(1, "World.")],
    ];
    const translations = new Map<number, TranslationEntry>([
      [0, entry("mirrored", "Привет.", "Привет.")],
      [1, entry("done", "World.", "Мир.")],
    ]);

    const text = renderStreamingPaired(paragraphs, translations, "ru");

    expect(text).toBe(
      ["Original:", "Привет. World.", "", "Русский:", "Привет. Мир."].join(
        "\n",
      ),
    );
  });

  // Property: paragraph-count parity — regardless of the translation-status
  // mix, the paired output always has exactly one Original block and one
  // target-language block per input paragraph, so the two sides can never
  // drift out of count.
  it("@WP-94-parity: always emits one Original block and one target-language block per paragraph, whatever the status mix", () => {
    const statuses: (TranslationEntry["status"] | undefined)[] = [
      "done",
      "pending",
      "translating",
      "failed",
      "mirrored",
      undefined,
    ];
    const paragraphs = statuses.map((_, i) => [win(i, `Paragraph ${i}.`)]);
    const translations = new Map<number, TranslationEntry>();
    statuses.forEach((status, i) => {
      if (status) {
        translations.set(
          i,
          entry(status, `Paragraph ${i}.`, `Translated ${i}.`),
        );
      }
    });

    const text = renderStreamingPaired(paragraphs, translations, "en");

    expect(text.match(/^Original:$/gm)?.length).toBe(paragraphs.length);
    expect(text.match(/^English:$/gm)?.length).toBe(paragraphs.length);
  });

  it("renders an empty string for an empty paragraph list", () => {
    expect(renderStreamingPaired([], new Map(), "en")).toBe("");
  });
});
