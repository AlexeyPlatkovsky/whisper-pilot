import { useEffect, useRef, useState } from "react";

/** A phrase in running text. A click or Enter starts editing; leaving it, or
 * removing it from the screen, commits a changed text. */
export function EditableText({
  text,
  label,
  title,
  editable,
  isPlaying = false,
  onPlay,
  onInput,
  onCommit,
}: {
  text: string;
  label: string;
  title?: string;
  editable: boolean;
  isPlaying?: boolean;
  /** On a click with the Option key. */
  onPlay?: () => void;
  onInput?: (text: string) => void;
  onCommit: (text: string) => void;
}) {
  // The text as it was when editing began. React must keep rendering it: any
  // write into the focused node moves the caret back to the start.
  const [original, setOriginal] = useState<string | null>(null);
  const isEditing = editable && original !== null;
  const unsaved = useRef<{ text: string; commit: typeof onCommit } | null>(
    null,
  );

  function commit() {
    const { current } = unsaved;
    unsaved.current = null;
    current?.commit(current.text);
  }
  useEffect(() => commit, []);

  return (
    <span
      className={`streaming-window wp-editable-text${isPlaying ? " is-playing" : ""}`}
      role="textbox"
      aria-label={label}
      aria-readonly={!isEditing}
      tabIndex={0}
      contentEditable={isEditing}
      suppressContentEditableWarning
      spellCheck
      title={title}
      onClick={(event) => {
        if (event.altKey && onPlay) return onPlay();
        const selection = window.getSelection();
        const isSelecting = selection !== null && !selection.isCollapsed;
        if (editable && !isEditing && !isSelecting) setOriginal(text);
      }}
      onKeyDown={(event) => {
        if (!editable || isEditing || event.key !== "Enter") return;
        event.preventDefault();
        setOriginal(text);
      }}
      onInput={(event) => {
        const next = event.currentTarget.textContent ?? "";
        unsaved.current = { text: next, commit: onCommit };
        onInput?.(next);
      }}
      onBlur={() => {
        setOriginal(null);
        commit();
      }}
    >
      {isEditing ? original : text}
    </span>
  );
}
