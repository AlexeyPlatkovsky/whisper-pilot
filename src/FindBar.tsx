import { useEffect, useRef, useState, type RefObject } from "react";
import { ActionIcon } from "./ActionIcon";
import { onFindRequest } from "./findRequest";
import { findText } from "./findText";
import { Icon } from "./Icon";
import { useMenuCommand } from "./useMenuCommand";

/** WebKit before 17.2 has no highlights; there a match is only scrolled to. */
function paint(name: string, ranges: Range[]) {
  if (typeof Highlight === "undefined") return;
  if (ranges.length > 0) CSS.highlights.set(name, new Highlight(...ranges));
  else CSS.highlights.delete(name);
}

function reveal(root: HTMLElement, match: Range) {
  const { top } = match.getBoundingClientRect();
  root.scrollTop +=
    top - root.getBoundingClientRect().top - root.clientHeight / 2;
}

/** The ⌘F bar over the text in `container`. */
export function FindBar({
  container,
  itemId,
}: {
  container: RefObject<HTMLElement | null>;
  itemId: number | null;
}) {
  const [isOpen, setIsOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<Range[]>([]);
  const [chosen, setChosen] = useState(0);
  const input = useRef<HTMLInputElement | null>(null);
  // A new query or item shows its first match, also when the text comes later.
  const isRevealDue = useRef(false);
  const current = Math.min(chosen, matches.length - 1);

  useMenuCommand("find", () => {
    setIsOpen(true);
    input.current?.focus();
    input.current?.select();
  });
  useEffect(
    () =>
      onFindRequest((requested) => {
        setIsOpen(true);
        setQuery(requested);
      }),
    [],
  );
  useEffect(() => {
    const root = container.current;
    if (!isOpen || !root) return;
    isRevealDue.current = true;
    setChosen(0);
    const refresh = () => {
      const found = findText(root, query);
      setMatches(found);
      if (isRevealDue.current && found[0]) {
        isRevealDue.current = false;
        reveal(root, found[0]);
      }
    };
    refresh();
    const observer = new MutationObserver(refresh);
    observer.observe(root, {
      childList: true,
      characterData: true,
      subtree: true,
    });
    return () => {
      observer.disconnect();
      setMatches([]);
    };
  }, [container, isOpen, itemId, query]);
  useEffect(() => {
    paint("wp-find", matches);
    paint("wp-find-current", matches.slice(current, current + 1));
    return () => {
      paint("wp-find", []);
      paint("wp-find-current", []);
    };
  }, [matches, current]);

  if (!isOpen) return null;

  function step(by: number) {
    if (matches.length === 0) return;
    const next = (current + by + matches.length) % matches.length;
    setChosen(next);
    if (container.current) reveal(container.current, matches[next]);
  }

  return (
    <div className="wp-find-bar" role="search">
      <Icon name="search" size={14} />
      <input
        ref={input}
        autoFocus
        type="text"
        aria-label="Find in transcript"
        placeholder="Find in transcript"
        value={query}
        onChange={(event) => setQuery(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") setIsOpen(false);
          if (event.key === "Enter") step(event.shiftKey ? -1 : 1);
        }}
      />
      <span className="wp-find-count" role="status">
        {matches.length > 0
          ? `${current + 1} of ${matches.length}`
          : query.trim() && "No matches"}
      </span>
      <ActionIcon
        icon="chevron-up"
        label="Previous match"
        onClick={() => step(-1)}
        disabled={matches.length === 0}
      />
      <ActionIcon
        icon="chevron-down"
        label="Next match"
        onClick={() => step(1)}
        disabled={matches.length === 0}
      />
      <ActionIcon
        icon="x"
        label="Close find"
        onClick={() => setIsOpen(false)}
      />
    </div>
  );
}
