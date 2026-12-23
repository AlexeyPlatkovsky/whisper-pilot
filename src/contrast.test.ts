import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { contrastRatio, WCAG_AA_CONTRAST_RATIO } from "./statusColors";

const base = readFileSync("src/styles/base.css", "utf8");
const tokens = readFileSync("src/tokens.css", "utf8");

function variables(css: string, selector: string) {
  const start = css.indexOf(`${selector} {`);
  const block = css.slice(start, css.indexOf("\n}", start));
  return Object.fromEntries(
    Array.from(block.matchAll(/(--[\w-]+):\s*([^;]+);/g), (match) => [
      match[1],
      match[2],
    ]),
  );
}

const light = {
  ...variables(tokens, ":root"),
  ...variables(base, ':root,\n:root[data-theme="light"]'),
};
const themes = {
  light,
  dark: { ...light, ...variables(base, ':root[data-theme="dark"]') },
};

function hex(theme: Record<string, string>, name: string): string {
  const reference = /^var\((--[\w-]+)\)$/.exec(theme[name]);
  return reference ? hex(theme, reference[1]) : theme[name];
}

const TEXT = ["--text", "--text-secondary", "--muted", "--accent-text"];
const TONES = Object.keys(light).filter((name) => name.startsWith("--tone-"));

it.each(Object.entries(themes))(
  "text is readable in the %s theme",
  (_, theme) => {
    const pairs = [
      // Panels, the window and the selected row carry text in every text colour.
      ...["--panel", "--bg", "--selected"].flatMap((background) =>
        TEXT.map((colour) => [colour, background]),
      ),
      // The status is written in the header; in the list it is only a dot.
      ...TONES.map((tone) => [tone, "--panel"]),
      ["--error", "--panel"],
      ["--wp-panel", "--accent-fill"],
    ];
    const tooFaint = pairs
      .map(([colour, background]) => ({
        colour,
        background,
        ratio: contrastRatio(hex(theme, colour), hex(theme, background)),
      }))
      .filter(({ ratio }) => ratio < WCAG_AA_CONTRAST_RATIO);

    expect(TONES).toHaveLength(9);
    expect(tooFaint).toEqual([]);
  },
);
