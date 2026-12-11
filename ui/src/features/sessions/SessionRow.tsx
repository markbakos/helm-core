import { useState } from "react";
import type { Session } from "../../shared/api/types";
import { StatusDot } from "./StatusDot";
import { STATE_LABEL, formatDuration } from "./status";

interface Props {
  session: Session;
  isOpen: boolean;
  onOpen: (session: Session) => void;
  onResume: (session: Session) => void;
  onDismiss: (session: Session) => void;
}

export function SessionRow({ session, isOpen, onOpen, onResume, onDismiss }: Props) {
  const [showAgents, setShowAgents] = useState(false);
  const isStopped = session.state === "stopped";
  const agentCount = session.subagents.length;

  return (
    <li className={`session ${isOpen ? "session-open" : ""}`}>
      <div className="session-main">
        <button className="session-open-button" onClick={() => onOpen(session)} aria-pressed={isOpen}>
          <StatusDot state={session.state} />
          <span className="session-text">
            <span className="session-title">{session.profile_name}</span>
            <span className="session-meta">
              {session.harness === "claude" ? "Claude Code" : "Codex"} · {STATE_LABEL[session.state]} {formatDuration(session.state_secs)}
              {isStopped && session.exit_code ? ` (exit ${session.exit_code})` : ""}
            </span>
          </span>
        </button>
        {isStopped && (
          <button className="link-button" onClick={() => onResume(session)}>
            Resume
          </button>
        )}
        <button className="icon-button" onClick={() => onDismiss(session)} aria-label={`${isStopped ? "Remove" : "Stop and remove"} ${session.profile_name} session in ${session.project_name}`}>
          ×
        </button>
      </div>
      {agentCount > 0 && (
        <div className="subagents">
          <button className="link-button" aria-expanded={showAgents} onClick={() => setShowAgents((value) => !value)}>
            {agentCount} sub-agent{agentCount === 1 ? "" : "s"}
          </button>
          {showAgents && (
            <ul className="subagent-list">
              {session.subagents.map((agent) => (
                <li key={agent.id}>
                  {agent.kind} · running {formatDuration(agent.running_secs)}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </li>
  );
}
