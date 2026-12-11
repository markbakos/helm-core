import { useEffect } from "react";
import type { Session } from "../../shared/api/types";
import { StatusDot } from "../sessions/StatusDot";
import { STATE_LABEL } from "../sessions/status";
import { TerminalView } from "./TerminalView";

interface Props {
  sessions: Session[];
  focusedId: string | null;
  onShowSessions: () => void;
  onHide: (session: Session) => void;
}

/** Terminals sit in a grid that adds columns as space allows and scrolls instead of shrinking them. */
export function TerminalArea({ sessions, focusedId, onShowSessions, onHide }: Props) {
  // Bring a terminal that was just opened or chosen into view.
  useEffect(() => {
    if (focusedId) document.getElementById(`pane-${focusedId}`)?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [focusedId]);

  if (sessions.length === 0) {
    return (
      <div className="stage-empty">
        <p>No terminal is open.</p>
        <button onClick={onShowSessions}>Show sessions</button>
      </div>
    );
  }
  return (
    <div className="panes">
      {sessions.map((session) => (
        <section key={session.id} id={`pane-${session.id}`} className="pane" aria-label={`${session.project_name}, ${session.profile_name}`}>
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
