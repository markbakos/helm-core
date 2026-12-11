import { useEffect, useState } from "react";
import type { Session } from "../../shared/api/types";
import { StatusDot } from "../sessions/StatusDot";
import { STATE_LABEL } from "../sessions/status";
import { TerminalView } from "./TerminalView";

interface Props {
  sessions: Session[];
  focusedId: string | null;
  onShowSessions: () => void;
  onMove: (draggedId: string, targetId: string) => void;
  onNudge: (id: string, step: -1 | 1) => void;
  onHide: (session: Session) => void;
}

/** Terminals sit in a grid that adds columns as space allows and scrolls instead of shrinking them. */
export function TerminalArea({ sessions, focusedId, onShowSessions, onMove, onNudge, onHide }: Props) {
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [dropTargetId, setDropTargetId] = useState<string | null>(null);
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
      {sessions.map((session, index) => (
        <section
          key={session.id}
          id={`pane-${session.id}`}
          className={`pane ${draggingId === session.id ? "pane-dragging" : ""} ${dropTargetId === session.id ? "pane-drop-target" : ""}`}
          aria-label={`${session.project_name}, ${session.profile_name}`}
          onDragOver={(event) => {
            if (draggingId === null) return;
            event.preventDefault();
            setDropTargetId(session.id);
          }}
          onDragLeave={() => setDropTargetId((current) => (current === session.id ? null : current))}
          onDrop={(event) => {
            event.preventDefault();
            if (draggingId !== null) onMove(draggingId, session.id);
            setDraggingId(null);
            setDropTargetId(null);
          }}
        >
          <header
            className="pane-header"
            draggable
            onDragStart={(event) => {
              event.dataTransfer.setData("text/plain", session.id);
              event.dataTransfer.effectAllowed = "move";
              setDraggingId(session.id);
            }}
            onDragEnd={() => {
              setDraggingId(null);
              setDropTargetId(null);
            }}
            title="Drag to rearrange"
          >
            <span className="grip" aria-hidden="true">
              ⠿
            </span>
            <StatusDot state={session.state} />
            <span className="pane-title">
              {session.project_name} <span className="muted">· {session.profile_name} · {STATE_LABEL[session.state]}</span>
            </span>
            <button className="icon-button" onClick={() => onNudge(session.id, -1)} disabled={index === 0} aria-label={`Move ${session.project_name} terminal earlier`} title="Move earlier">
              ‹
            </button>
            <button className="icon-button" onClick={() => onNudge(session.id, 1)} disabled={index === sessions.length - 1} aria-label={`Move ${session.project_name} terminal later`} title="Move later">
              ›
            </button>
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
