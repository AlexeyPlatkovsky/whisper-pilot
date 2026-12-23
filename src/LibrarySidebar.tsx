import { useState } from "react";
import { requestFind } from "./findRequest";
import { Icon } from "./Icon";
import type { Library } from "./ipc";
import { ModeToggle } from "./ModeToggle";
import type { StatusView } from "./status";
import { useLibraryTextSearch } from "./useLibraryTextSearch";

export interface LibraryItem {
  id: number;
  title: string;
  created_at_ms: number;
}

/** The left column of every mode: the mode switch, the search and the list. */
export function LibrarySidebar<Item extends LibraryItem>({
  mode,
  noun,
  items,
  activeId,
  durationOf,
  statusOf,
  onOpen,
  onRename,
  onDelete,
  onSelectMeeting = () => {},
  onSelectStreaming = () => {},
  onSelectRecorder = () => {},
}: {
  mode: Library;
  /** What the items are called, in the singular. */
  noun: string;
  items: Item[];
  activeId: number | null;
  durationOf: (item: Item) => string;
  statusOf: (item: Item) => StatusView;
  onOpen: (id: number) => void;
  onRename: (item: Item) => void;
  onDelete: (item: Item) => void;
  onSelectMeeting?: () => void;
  onSelectStreaming?: () => void;
  onSelectRecorder?: () => void;
}) {
  const [search, setSearch] = useState("");
  const query = search.trim().toLocaleLowerCase();
  const foundByText = useLibraryTextSearch(mode, query);
  const found = items.filter(
    (item) =>
      item.title.toLocaleLowerCase().includes(query) ||
      foundByText.has(item.id),
  );
  function open(id: number) {
    onOpen(id);
    if (foundByText.has(id)) requestFind(query);
  }
  return (
    <aside className="wp-sidebar">
      <ModeToggle
        mode={mode}
        onSelectMeeting={onSelectMeeting}
        onSelectStreaming={onSelectStreaming}
        onSelectRecorder={onSelectRecorder}
      />
      <div className="wp-search">
        <Icon name="search" size={16} />
        <input
          type="search"
          className="wp-search-input"
          placeholder={`Search ${noun}s...`}
          aria-label={`Search ${noun}s`}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
      </div>
      {/* The empty-state copy stays outside the list: a list may only own
          list items. */}
      {items.length === 0 ? (
        <p className="wp-info-muted">No {noun}s yet</p>
      ) : found.length === 0 ? (
        <p className="wp-info-muted">No matches</p>
      ) : (
        // WebKit drops the implicit list role from a <ul> styled
        // `list-style: none`, and from flex list items. The roles restore it.
        <ul className="wp-meeting-list" role="list">
          {found.map((item) => (
            <LibraryRow
              key={item.id}
              title={item.title}
              when={new Date(item.created_at_ms).toLocaleDateString()}
              duration={durationOf(item)}
              status={statusOf(item)}
              selected={item.id === activeId}
              onSelect={() => open(item.id)}
              onRename={() => onRename(item)}
              onDelete={() => onDelete(item)}
            />
          ))}
        </ul>
      )}
    </aside>
  );
}

function LibraryRow({
  title,
  when,
  duration,
  status,
  selected,
  onSelect,
  onRename,
  onDelete,
}: {
  title: string;
  when: string;
  duration: string;
  status: StatusView;
  selected: boolean;
  onSelect: () => void;
  onRename: () => void;
  onDelete: () => void;
}) {
  return (
    <li
      className={`wp-meeting-row${selected ? " is-selected" : ""}`}
      role="listitem"
      aria-label={title}
    >
      {/* The dot is the row's whole status surface: colour for a glance, the
          `title` tooltip on hover, and the same words to a screen reader. */}
      <span
        className={`wp-meeting-dot wp-tone--${status.tone} wp-status--${status.statusKey}`}
        role="img"
        aria-label={status.label}
        title={status.label}
      />
      <button
        type="button"
        className="wp-meeting-open"
        aria-label={`Open ${title}`}
        aria-current={selected ? "page" : undefined}
        onClick={onSelect}
      >
        <div className="wp-meeting-text">
          {/* Long names are clipped to keep the sidebar at its fixed width, so
              the tooltip is the only way left to read one in full. */}
          <span className="wp-meeting-title" title={title}>
            {title}
          </span>
          <div className="wp-meeting-meta">
            <span>{when}</span>
            <span>{duration}</span>
          </div>
        </div>
      </button>
      <span className="wp-meeting-actions">
        {status.spinning ? (
          // An item that is being worked on is neither renamed nor deleted.
          // The dot already names the state to a screen reader.
          <span className="wp-meeting-busy" aria-hidden="true">
            <Icon
              name="refresh-cw"
              size={13}
              className={`wp-spin wp-tone--${status.tone} wp-status--${status.statusKey}`}
            />
          </span>
        ) : (
          <>
            <button
              type="button"
              aria-label={`Rename ${title}`}
              onClick={onRename}
            >
              <Icon name="pencil" size={13} />
            </button>
            <button
              type="button"
              aria-label={`Delete ${title}`}
              onClick={onDelete}
            >
              <Icon name="trash-2" size={13} />
            </button>
          </>
        )}
      </span>
    </li>
  );
}
