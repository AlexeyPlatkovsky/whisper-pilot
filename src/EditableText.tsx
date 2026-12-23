import { useEffect, useRef, useState } from "react";

const PAUSE_BEFORE_COMMIT_MS = 1_000;

/** A phrase in running text. A click or Enter starts editing. A changed text is
 * committed after a pause in typing, when the phrase is left with Enter or in
 * any other way, and when it goes away from the screen. */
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
  // What was typed is unknown to React, so the node is not used again.
  const [editCount, setEditCount] = useState(0);
  const isEditing = editable && original !== null;
  const unsaved = useRef<{
    text: string;
    commit: typeof onCommit;
    timer: ReturnType<typeof setTimeout>;
  } | null>(null);

  function commit() {
    const { current } = unsaved;
    if (!current) return;
    unsaved.current = null;
    clearTimeout(current.timer);
    current.commit(current.text);
  }
  useEffect(() => commit, []);

  return (
    <span
      key={editCount}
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
        // 229: Enter that ends the input of a composed character.
        if (!editable || event.key !== "Enter" || event.keyCode === 229) return;
        event.preventDefault();
        if (isEditing) event.currentTarget.blur();
        else setOriginal(text);
      }}
      onPaste={(event) => {
        // A phrase is one line, and rich text would bring its own elements.
        event.preventDefault();
        const pasted = event.clipboardData.getData("text/plain");
        document.execCommand("insertText", false, pasted.replace(/\s+/g, " "));
      }}
      onInput={(event) => {
        const next = event.currentTarget.textContent ?? "";
        clearTimeout(unsaved.current?.timer);
        unsaved.current = {
          text: next,
          commit: onCommit,
          timer: setTimeout(commit, PAUSE_BEFORE_COMMIT_MS),
        };
        onInput?.(next);
      }}
      onBlur={() => {
        commit();
        if (!isEditing) return;
        setOriginal(null);
        setEditCount((count) => count + 1);
      }}
    >
      {isEditing ? original : text}
    </span>
  );
}
