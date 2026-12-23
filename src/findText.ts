// What is on the screen beside the text itself.
const NOT_TEXT =
  "button, .wp-speaker-head, .wp-translation-meta, .wp-translation-columns--header";

/** The places in `root` where `query` occurs, in reading order. Case, `ё` and
 * the kind of space do not matter; `library_search.rs` follows the same rules. */
export function findText(root: Element, query: string): Range[] {
  const words = query.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const pattern = words
    .map((word) => word.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&"))
    .join("\\s+")
    .replace(/[её]/gi, "[её]");

  const nodes: { node: Text; start: number }[] = [];
  let text = "";
  let block: Element | null = null;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const node = walker.currentNode as Text;
    if (node.parentElement?.closest(NOT_TEXT)) continue;
    const nodeBlock = node.parentElement?.closest("p, div") ?? null;
    if (nodeBlock !== block) text += "\n";
    block = nodeBlock;
    nodes.push({ node, start: text.length });
    text += node.data;
  }

  let position = 0;
  const boundary = (offset: number): [Text, number] => {
    while (
      position < nodes.length - 1 &&
      nodes[position].start + nodes[position].node.length < offset
    )
      position += 1;
    const { node, start } = nodes[position];
    return [node, Math.max(0, offset - start)];
  };
  return Array.from(text.matchAll(new RegExp(pattern, "giu")), (match) => {
    const range = document.createRange();
    range.setStart(...boundary(match.index));
    range.setEnd(...boundary(match.index + match[0].length));
    return range;
  });
}
