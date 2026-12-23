import { GrowingTextarea } from "./GrowingTextarea";
import { Icon } from "./Icon";

export interface MfuText {
  summary: string;
  decisions: string;
  action_items: string;
  open_questions: string;
  participants: string;
}

const SECTIONS: [keyof MfuText, string][] = [
  ["summary", "Summary"],
  ["decisions", "Decisions"],
  ["action_items", "Action Items"],
  ["open_questions", "Open Questions"],
  ["participants", "Participants"],
];

/** The editable meeting follow-up beside a transcript. */
export function MfuPanel({
  mfu,
  note,
  disabled,
  onEdit,
}: {
  mfu: MfuText | null;
  note?: string;
  disabled: boolean;
  onEdit: (field: keyof MfuText, value: string) => void;
}) {
  return (
    <aside className="wp-mfu">
      {mfu ? (
        <div className="wp-mfu-content">
          {note && <p className="wp-mfu-outdated">{note}</p>}
          {SECTIONS.map(([field, heading]) => (
            <section className="wp-mfu-section" key={field}>
              <h3 className="wp-mfu-heading">{heading}</h3>
              <GrowingTextarea
                className="wp-mfu-text wp-mfu-textarea"
                aria-label={heading}
                value={mfu[field]}
                onChange={(event) => onEdit(field, event.target.value)}
                disabled={disabled}
              />
            </section>
          ))}
        </div>
      ) : (
        <div className="wp-mfu-placeholder">
          <div className="wp-mfu-icon-frame">
            <Icon name="sparkles" size={32} />
          </div>
          <p className="wp-mfu-title">Run MFU Craft</p>
          <p className="wp-mfu-subtitle">
            Generate summary, decisions, action items, and open questions.
          </p>
        </div>
      )}
    </aside>
  );
}
