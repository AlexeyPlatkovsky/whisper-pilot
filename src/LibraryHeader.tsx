import type { ReactNode } from "react";
import { AppLogo, Icon } from "./Icon";
import { collapseToBubble } from "./ipc";
import type { StatusView } from "./status";
import { useMenuCommand } from "./useMenuCommand";

/** The top row of every mode. `children` are the mode's own actions. It shares
 * the row with the window's traffic lights, which macOS draws itself. */
export function LibraryHeader({
  noun,
  title,
  status,
  timer,
  progress = null,
  sidebarOpen,
  newDisabled,
  settingsDisabled = false,
  editDisabled,
  onToggleSidebar,
  onNew,
  onOpenSettings,
  onRename,
  onDelete,
  children,
}: {
  /** What an item is called, in the singular. */
  noun: string;
  title: string;
  status: StatusView | null;
  timer: string;
  /** Percent done, where it is known. */
  progress?: number | null;
  sidebarOpen: boolean;
  newDisabled: boolean;
  settingsDisabled?: boolean;
  /** Renaming and deleting the open item. */
  editDisabled: boolean;
  onToggleSidebar: () => void;
  onNew: () => void;
  onOpenSettings: () => void;
  onRename: () => void;
  onDelete: () => void;
  children: ReactNode;
}) {
  useMenuCommand("new", newDisabled ? null : onNew);
  useMenuCommand("settings", settingsDisabled ? null : onOpenSettings);
  const color =
    status && `wp-tone--${status.tone} wp-status--${status.statusKey}`;
  return (
    <header className="wp-header" data-tauri-drag-region="deep">
      <div className="wp-header-lead">
        <div className="wp-header-left">
          <span
            className="wp-traffic-space"
            aria-hidden="true"
            data-tauri-drag-region
          />
          <button
            type="button"
            className="wp-logo-button"
            aria-label="Collapse to floating bubble"
            onClick={() => void collapseToBubble()}
          >
            <AppLogo size={28} />
          </button>
          <div className="wp-action-group">
            <button
              type="button"
              className="wp-icon-btn"
              aria-label="Toggle sidebar"
              aria-pressed={sidebarOpen}
              onClick={onToggleSidebar}
            >
              <Icon name="panel-left" size={18} />
            </button>
            <span className="wp-sep" />
            <button
              type="button"
              className="wp-icon-btn"
              aria-label={`New ${noun}`}
              title={`New ${noun} (⌘N)`}
              onClick={onNew}
              disabled={newDisabled}
            >
              <Icon name="plus" size={18} />
            </button>
            <span className="wp-sep" />
            <button
              type="button"
              className="wp-icon-btn"
              aria-label="Settings"
              title="Settings (⌘,)"
              onClick={onOpenSettings}
              disabled={settingsDisabled}
            >
              <Icon name="settings" size={18} />
            </button>
          </div>
        </div>

        <div className="wp-title-group">
          <h1 className="wp-title" title={title}>
            {title}
          </h1>
          <button
            type="button"
            className="wp-icon-btn wp-icon-btn--ghost"
            aria-label={`Rename ${noun}`}
            onClick={onRename}
            disabled={editDisabled}
          >
            <Icon name="pencil" size={14} />
          </button>
          <button
            type="button"
            className="wp-icon-btn wp-icon-btn--ghost"
            aria-label={`Delete ${noun}`}
            onClick={onDelete}
            disabled={editDisabled}
          >
            <Icon name="trash-2" size={14} />
          </button>
        </div>
      </div>

      <div className="wp-header-right">
        <div className="wp-status" role="status">
          {status && (
            <>
              <Icon
                name={status.icon}
                size={14}
                className={`${status.spinning ? "wp-spin " : ""}${color}`}
              />
              <span className={`wp-status-label ${color}`}>{status.label}</span>
              {status.showTimer && (
                // A clock that is read out every second hides everything else.
                <span className="wp-status-timer" aria-hidden="true">
                  {timer}
                </span>
              )}
              {progress !== null && (
                <span className="wp-status-progress">
                  <progress
                    className="wp-status-progress-bar"
                    value={progress}
                    max={100}
                    aria-label="Transcription progress"
                  />
                  <span className="wp-status-progress-label">{progress}%</span>
                </span>
              )}
            </>
          )}
        </div>
        <div className="wp-action-group">{children}</div>
      </div>
    </header>
  );
}
