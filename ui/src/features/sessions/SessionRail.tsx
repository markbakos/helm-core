import type { Session } from "../../shared/api/types";
import { SessionRow } from "./SessionRow";
import { groupByProject, needsYou } from "./status";

interface Props {
  sessions: Session[];
  openIds: string[];
  onOpen: (session: Session) => void;
  onResume: (session: Session) => void;
  onDismiss: (session: Session) => void;
}

export function SessionRail({ sessions, openIds, onOpen, onResume, onDismiss }: Props) {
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
              <li key={session.id}>
                <button className="queue-item" onClick={() => onOpen(session)}>
                  <span className="dot dot-needs_you" aria-hidden="true" />
                  {session.project_name} <span className="muted">· {session.profile_name}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {groupByProject(sessions).map((group) => (
        <section key={group.projectId} aria-label={group.name}>
          <h2>{group.name}</h2>
          <ul>
            {group.sessions.map((session) => (
              <SessionRow key={session.id} session={session} isOpen={openIds.includes(session.id)} onOpen={onOpen} onResume={onResume} onDismiss={onDismiss} />
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
