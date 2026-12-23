/** A stretch of speech with its times. */
export interface Cue {
  start_ms: number;
  end_ms: number;
  text: string;
  speaker?: string;
}

/** Two lines of subtitles, by the usual limit of 42 characters a line. */
const MAX_CUE_CHARS = 84;

/** Where to end a cue: at punctuation in its second half, or at a space. */
function cutPosition(text: string): number {
  const head = text.slice(0, MAX_CUE_CHARS + 1);
  const punctuation = Math.max(
    ...[...head.matchAll(/[.!?…,;:](?=\s)/g)].map(({ index }) => index + 1),
    0,
  );
  if (punctuation > MAX_CUE_CHARS / 2) return punctuation;
  const space = head.lastIndexOf(" ");
  return space > 0 ? space : MAX_CUE_CHARS;
}

/** Cuts a long phrase into readable cues. How long each one lasts follows from
 * its share of the letters, since words have no times of their own. */
function splitCue(cue: Cue): Cue[] {
  const text = cue.text.replace(/\s+/g, " ").trim();
  const parts: Cue[] = [];
  const timeAt = (position: number) =>
    Math.round(
      cue.start_ms + ((cue.end_ms - cue.start_ms) * position) / text.length,
    );
  let start = 0;
  while (start < text.length) {
    const rest = text.slice(start);
    const isLast = rest.length <= MAX_CUE_CHARS;
    const end = isLast ? text.length : start + cutPosition(rest);
    parts.push({
      ...cue,
      start_ms: timeAt(start),
      end_ms: timeAt(end),
      text: text.slice(start, end),
    });
    start = text[end] === " " ? end + 1 : end;
  }
  return parts;
}

function timestamp(ms: number, decimalMark: string): string {
  const pad = (value: number, length = 2) =>
    Math.floor(value).toString().padStart(length, "0");
  const time = [ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60];
  return `${time.map((value) => pad(value)).join(":")}${decimalMark}${pad(ms % 1000, 3)}`;
}

/** The speaker is named where the speaker changes. */
export function subtitles(type: "srt" | "vtt", spoken: Cue[]): string {
  const cues = spoken.flatMap(splitCue);
  const blocks = cues.map(({ start_ms, end_ms, text, speaker }, index) => {
    const isNewSpeaker = speaker && speaker !== cues[index - 1]?.speaker;
    const line = isNewSpeaker ? `${speaker}: ${text}` : text;
    const [start, end] = [start_ms, end_ms].map((ms) =>
      timestamp(ms, type === "srt" ? "," : "."),
    );
    return type === "srt"
      ? `${index + 1}\n${start} --> ${end}\n${line}\n`
      : `${start} --> ${end}\n${line.replace(/&/g, "&amp;").replace(/</g, "&lt;")}\n`;
  });
  return [...(type === "vtt" ? ["WEBVTT\n"] : []), ...blocks].join("\n");
}
