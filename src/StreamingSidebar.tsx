import { useState } from "react";
import type { StreamingSessionSummary } from "./ipc";
import { Icon } from "./Icon";
import { ModeToggle } from "./ModeToggle";
import { StreamingSessionRow } from "./StreamingSessionRow";
import { formatClockTime } from "./streamingText";
import {
  resolveStreamingRowStatus,
  resolveStreamingWidgetStatus,
} from "./streamingStatus";
import type { StatusView } from "./status";

interface StreamingSidebarProps {
  sessions: StreamingSessionSummary[];
  activeId: number | null;
  /** The meeting that is being captured. */
  liveId: number | null;
  isStarting: boolean;
  activeWidget: StatusView;
  onOpen: (id: number) => void;
  onRename: (id: number, title: string) => void;
  onDelete: (id: number, title: string) => void;
  onSelectMeeting: () => void;
  onSelectRecorder?: () => void;
}

/** Library navigation does not own capture state; it only projects it. */
export function StreamingSidebar({
  sessions,
  activeId,
  liveId,
  isStarting,
  activeWidget,
  onOpen,
  onRename,
  onDelete,
  onSelectMeeting,
  onSelectRecorder,
}: StreamingSidebarProps) {
  const [search, setSearch] = useState("");
  const query = search.trim().toLocaleLowerCase();
  const found =
    query.length < 3
      ? sessions
      : sessions.filter((session) =>
          session.title.toLocaleLowerCase().includes(query),
        );
  return (
    <aside className="wp-sidebar">
      <ModeToggle
        mode="streaming"
        onSelectMeeting={onSelectMeeting}
        onSelectStreaming={() => {}}
        onSelectRecorder={onSelectRecorder}
      />
      <div className="wp-search">
        <Icon name="search" size={16} />
        <input
          type="search"
          className="wp-search-input"
          placeholder="Search meetings..."
          aria-label="Search meetings"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
      </div>
      {sessions.length === 0 ? (
        <p className="wp-info-muted">No meetings yet</p>
      ) : found.length === 0 ? (
        <p className="wp-info-muted">No matches</p>
      ) : (
        <ul className="wp-meeting-list" role="list">
          {found.map((session) => (
            <StreamingSessionRow
              key={session.id}
              title={session.title}
              when={new Date(session.created_at_ms).toLocaleDateString()}
              dur={formatClockTime(Math.max(0, session.duration_ms ?? 0))}
              status={
                session.id === liveId
                  ? resolveStreamingWidgetStatus(
                      isStarting ? "starting" : "on-air",
                    )
                  : session.id === activeId
                    ? activeWidget
                    : resolveStreamingRowStatus(session.status)
              }
              selected={activeId === session.id}
              onSelect={() => onOpen(session.id)}
              onRename={() => onRename(session.id, session.title)}
              onDelete={() => onDelete(session.id, session.title)}
            />
          ))}
        </ul>
      )}
    </aside>
  );
}
