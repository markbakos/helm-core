import type { Session } from "../../shared/api/types";
import { StatusDot } from "../sessions/StatusDot";
import { STATE_LABEL } from "../sessions/status";
import { TerminalView } from "./TerminalView";

interface Props {
  sessions: Session[];
  columns: 1 | 2;
  focusedId: string | null;
  onHide: (session: Session) => void;
}

export function TerminalArea({ sessions, columns, focusedId, onHide }: Props) {
  if (sessions.length === 0) {
    return <p className="stage-empty">Open a session from the list, or start a new one.</p>;
  }
  return (
    <div className="panes" style={{ gridTemplateColumns: `repeat(${Math.min(columns, sessions.length)}, minmax(0, 1fr))` }}>
      {sessions.map((session) => (
        <section key={session.id} className="pane" aria-label={`${session.project_name}, ${session.profile_name}`}>
          <header className="pane-header">
            <StatusDot state={session.state} />
            <span className="pane-title">
              {session.project_name} <span className="muted">· {session.profile_name} · {STATE_LABEL[session.state]}</span>
            </span>
            <button className="icon-button" onClick={() => onHide(session)} aria-label={`Hide terminal for ${session.project_name}; the session keeps running`} title="Hide (keeps running)">
              –
            </button>
          </header>
          <TerminalView sessionId={session.id} shouldFocus={session.id === focusedId} />
        </section>
      ))}
    </div>
  );
}
