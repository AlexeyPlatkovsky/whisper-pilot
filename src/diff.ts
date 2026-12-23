export type DiffSpan = { type: "same" | "del" | "add"; text: string };

/** Beyond this many changed tokens a word-by-word comparison helps nobody and
 * its memory grows with the square of the changes. */
const MAX_EDITS = 3_000;

function tokenize(s: string): string[] {
  return s.match(/\S+|\s+/g) ?? [];
}

/** Word/whitespace-token diff by Myers' greedy algorithm. Its cost grows with
 * the number of changes, not with the product of both lengths, so an hour-long
 * transcript with light edits stays cheap. */
export function computeWordDiff(original: string, updated: string): DiffSpan[] {
  const a = tokenize(original);
  const b = tokenize(updated);
  const trace = shortestEdit(a, b);
  if (trace === null) {
    return [
      ...a.map((text) => ({ type: "del" as const, text })),
      ...b.map((text) => ({ type: "add" as const, text })),
    ];
  }

  const spans: DiffSpan[] = [];
  let x = a.length;
  let y = b.length;
  for (let edits = trace.length - 1; edits >= 0; edits--) {
    const reached = trace[edits];
    const k = x - y;
    const fromAdd = stepsDown(reached, edits, k);
    const previousK = fromAdd ? k + 1 : k - 1;
    const previousX = edits === 0 ? 0 : furthest(reached, edits, previousK);
    const previousY = edits === 0 ? 0 : previousX - previousK;
    while (x > previousX && y > previousY) {
      spans.push({ type: "same", text: a[--x] });
      y--;
    }
    if (edits === 0) break;
    if (fromAdd) spans.push({ type: "add", text: b[--y] });
    else spans.push({ type: "del", text: a[--x] });
  }
  return spans.reverse();
}

/** For each number of edits, the furthest position in `a` on every diagonal
 * before that edit; null when the texts differ too much. */
function shortestEdit(a: string[], b: string[]): Int32Array[] | null {
  const trace: Int32Array[] = [];
  let reached = new Int32Array(3);
  const limit = Math.min(a.length + b.length, MAX_EDITS);
  for (let edits = 0; edits <= limit; edits++) {
    trace.push(reached);
    // One more diagonal on each side, plus a border cell.
    const next = new Int32Array(2 * edits + 5).fill(-1);
    for (let k = -edits; k <= edits; k += 2) {
      let x = 0;
      if (edits > 0) {
        x = stepsDown(reached, edits, k)
          ? furthest(reached, edits, k + 1)
          : furthest(reached, edits, k - 1) + 1;
      }
      let y = x - k;
      while (x < a.length && y < b.length && a[x] === b[y]) {
        x++;
        y++;
      }
      next[k + edits + 2] = x;
      if (x >= a.length && y >= b.length) return trace;
    }
    reached = next;
  }
  return null;
}

/** `reached` holds the diagonals of the previous number of edits. */
function furthest(reached: Int32Array, edits: number, k: number): number {
  return reached[k + edits + 1];
}

function stepsDown(reached: Int32Array, edits: number, k: number): boolean {
  return (
    k === -edits ||
    (k !== edits &&
      furthest(reached, edits, k - 1) < furthest(reached, edits, k + 1))
  );
}

/** Joins neighbours of one kind, so a long text needs few elements on screen. */
export function mergeSpans(spans: DiffSpan[]): DiffSpan[] {
  const merged: DiffSpan[] = [];
  for (const span of spans) {
    const last = merged.at(-1);
    if (last?.type === span.type) last.text += span.text;
    else merged.push({ ...span });
  }
  return merged;
}
