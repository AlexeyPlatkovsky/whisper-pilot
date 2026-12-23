import { describe, expect, it } from "vitest";
import { subtitles } from "./subtitles";

describe("subtitles", () => {
  it("writes numbered SRT cues with the speaker where it changes", () => {
    const cues = [
      { start_ms: 0, end_ms: 1_500, text: "Hi", speaker: "Anna" },
      { start_ms: 1_500, end_ms: 2_000, text: "all", speaker: "Anna" },
      { start_ms: 3_661_007, end_ms: 3_662_000, text: "Hey", speaker: "Boris" },
    ];

    expect(subtitles("srt", cues)).toBe(
      [
        "1\n00:00:00,000 --> 00:00:01,500\nAnna: Hi\n",
        "2\n00:00:01,500 --> 00:00:02,000\nall\n",
        "3\n01:01:01,007 --> 01:01:02,000\nBoris: Hey\n",
      ].join("\n"),
    );
  });

  it("writes WebVTT with its header and escaped markup", () => {
    const cue = { start_ms: 0, end_ms: 1_000, text: "a < b & c" };

    expect(subtitles("vtt", [cue])).toBe(
      "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\na &lt; b &amp; c\n",
    );
  });

  it("cuts a long phrase at punctuation or a space and keeps every word in order", () => {
    const text = `${"word ".repeat(12)}end. ${"Next ".repeat(30)}${"x".repeat(100)}`;
    const cue = { start_ms: 10_000, end_ms: 40_000, text };

    const blocks = subtitles("srt", [cue]).trim().split("\n\n");
    const lines = blocks.map((block) => block.split("\n")[2]);
    const times = blocks.map((block) => block.split("\n")[1].split(" --> "));

    expect(lines.every((line) => line.length <= 84)).toBe(true);
    expect(lines[0]).toMatch(/end\.$/);
    expect(lines.join(" ").replace(/\s/g, "")).toBe(text.replace(/\s/g, ""));
    expect(times[0][0]).toBe("00:00:10,000");
    expect(times.at(-1)?.[1]).toBe("00:00:40,000");
    times.slice(1).forEach(([start], index) => {
      expect(start >= times[index][1]).toBe(true);
    });
  });

  it("leaves out silence", () => {
    expect(subtitles("srt", [{ start_ms: 0, end_ms: 9, text: "  " }])).toBe("");
  });
});
