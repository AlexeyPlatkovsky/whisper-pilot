import { useState, type FormEvent } from "react";
import { ConfirmDialog } from "./ConfirmDialog";
import { trapTabFocus } from "./trapTabFocus";

const MAX_TITLE_LENGTH = 120;

/** What the user is asked about, and for which item. */
export interface LibraryDialog {
  kind: "rename" | "delete" | "clear";
  id: number;
  title: string;
}

/** Renaming, deleting and clearing an item of a library. An action that is
 * rejected leaves its dialog open, so that it can be tried again. */
export function LibraryDialogs({
  dialog,
  noun,
  deleteWarning,
  clearWarning,
  onClose,
  onRename,
  onDelete,
  onClear,
}: {
  dialog: LibraryDialog | null;
  noun: string;
  deleteWarning: string;
  clearWarning: string;
  onClose: () => void;
  onRename: (id: number, title: string) => Promise<void>;
  onDelete: (id: number) => Promise<void>;
  onClear: (id: number) => Promise<void>;
}) {
  if (!dialog) return null;
  const { kind, id, title } = dialog;
  if (kind === "rename")
    return (
      <RenameDialog
        key={id}
        noun={noun}
        title={title}
        onCancel={onClose}
        onSave={(next) => onRename(id, next).then(onClose)}
      />
    );
  return kind === "delete" ? (
    <ConfirmDialog
      label={`Delete ${title}`}
      title={`Delete ${title}?`}
      description={deleteWarning}
      confirmLabel="Delete"
      destructive
      onCancel={onClose}
      onConfirm={() => onDelete(id).then(onClose)}
    />
  ) : (
    <ConfirmDialog
      label={`Clear ${noun}`}
      title={`Clear ${noun}?`}
      description={clearWarning}
      confirmLabel={`Clear ${noun}`}
      destructive
      onCancel={onClose}
      onConfirm={() => onClear(id).then(onClose)}
    />
  );
}

function RenameDialog({
  noun,
  title,
  onCancel,
  onSave,
}: {
  noun: string;
  title: string;
  onCancel: () => void;
  onSave: (title: string) => Promise<void>;
}) {
  const [draft, setDraft] = useState(title);
  const [error, setError] = useState<string | null>(null);
  const fieldName = `${noun[0].toUpperCase()}${noun.slice(1)} title`;

  async function save(event: FormEvent) {
    event.preventDefault();
    const next = draft.trim();
    if (!next) return setError(`${fieldName} is required`);
    if (Array.from(next).length > MAX_TITLE_LENGTH)
      return setError(
        `${fieldName} must be ${MAX_TITLE_LENGTH} characters or fewer`,
      );
    try {
      await onSave(next);
    } catch (reason) {
      setError(String(reason));
    }
  }

  return (
    <div className="modal-overlay">
      <form
        className="modal-panel confirm-modal"
        role="dialog"
        aria-modal="true"
        aria-label={`Rename ${noun}`}
        onSubmit={(event) => void save(event)}
        onKeyDown={(event) => {
          trapTabFocus(event);
          if (event.key !== "Escape") return;
          event.preventDefault();
          event.stopPropagation();
          onCancel();
        }}
      >
        <div className="modal-header">
          <span className="modal-title">Rename {noun}</span>
        </div>
        <label htmlFor="library-item-title">{fieldName}</label>
        <input
          id="library-item-title"
          type="text"
          value={draft}
          autoFocus
          onFocus={(event) => event.currentTarget.select()}
          onChange={(event) => {
            setDraft(event.target.value);
            setError(null);
          }}
          aria-invalid={error ? true : undefined}
        />
        {error && <p role="alert">{error}</p>}
        <div className="confirm-actions">
          <button type="button" className="modal-button" onClick={onCancel}>
            Cancel
          </button>
          <button type="submit" className="modal-button modal-button--primary">
            Save
          </button>
        </div>
      </form>
    </div>
  );
}
