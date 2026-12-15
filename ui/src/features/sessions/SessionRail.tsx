import type { Session } from "../../shared/api/types";
import { tagStyle } from "../../shared/lib/color";
import { SessionRow } from "./SessionRow";
import { displayName } from "./sessionName";
import { groupByProject, needsYou } from "./status";

interface Props {
  sessions: Session[];
  /** Project colour by project id. */
  colors: Record<string, string>;
  openIds: string[];
  onOpen: (session: Session) => void;
  onResume: (session: Session) => void;
  onDismiss: (session: Session) => void;
  onRename: (session: Session, name: string) => void;
}

export function SessionRail({ colors, sessions, openIds, onOpen, onResume, onDismiss, onRename }: Props) {
  const waiting = needsYou(sessions);
  if (sessions.length === 0) {
    return <p className="rail-empty">No sessions yet. Start one with “New session”.</p>;
  }
  return (
    <div className="rail-content">
      {waiting.length > 0 && (
        <section aria-labelledby="needs-you-heading" className="queue">
          <h2 id="needs-you-heading">Needs you ({waiting.length})</h2>
          <ul>
            {waiting.map((session) => (
              <li key={session.id} className="tagged" style={tagStyle(colors[session.project_id])}>
                <button className="queue-item" onClick={() => onOpen(session)}>
                  <span className="dot dot-needs_you" aria-hidden="true" />
                  {displayName(session)} <span className="muted">· {[session.project_name, session.profile_name].filter(Boolean).join(" · ")}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {groupByProject(sessions).map((group) => (
        <section key={group.projectId} aria-label={group.name} className="tagged" style={tagStyle(colors[group.projectId])}>
          <h2>{group.name}</h2>
          <ul>
            {group.sessions.map((session) => (
              <SessionRow key={session.id} session={session} isOpen={openIds.includes(session.id)} onOpen={onOpen} onResume={onResume} onDismiss={onDismiss} onRename={onRename} />
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
