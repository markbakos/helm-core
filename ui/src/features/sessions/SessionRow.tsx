import { useState } from "react";
import type { Session } from "../../shared/api/types";
import { NameEditor } from "./NameEditor";
import { StatusDot } from "./StatusDot";
import { displayName, renameTriggers } from "./sessionName";
import { STATE_LABEL, formatDuration } from "./status";

interface Props {
  session: Session;
  isOpen: boolean;
  onOpen: (session: Session) => void;
  onResume: (session: Session) => void;
  onDismiss: (session: Session) => void;
  onRename: (session: Session, name: string) => void;
}

export function SessionRow({ session, isOpen, onOpen, onResume, onDismiss, onRename }: Props) {
  const [showAgents, setShowAgents] = useState(false);
  const [isRenaming, setIsRenaming] = useState(false);
  const isStopped = session.state === "stopped";
  const agentCount = session.subagents.length;
  const isCommand = session.harness === "task";
  const tool = session.harness === "claude" ? "Claude Code" : session.harness === "codex" ? "Codex" : "Command";
  const details = `${isCommand ? session.project_name : session.profile_name} · ${tool} · ${isCommand && !isStopped ? "Running" : STATE_LABEL[session.state]} ${formatDuration(session.state_secs)}${isStopped && session.exit_code ? ` (exit ${session.exit_code})` : ""}`;

  return (
    <li className={`session ${isOpen ? "session-open" : ""}`}>
      <div className="session-main">
        {/* While renaming, the row is not a button: a text box cannot live inside one. */}
        {isRenaming ? (
          <div className="session-open-button">
            <StatusDot state={session.state} />
            <span className="session-text">
              <NameEditor
                initial={session.name ?? ""}
                onCommit={(name) => {
                  setIsRenaming(false);
                  if (name.trim() !== (session.name ?? "")) onRename(session, name);
                }}
                onCancel={() => setIsRenaming(false)}
              />
              <span className="session-meta">{details}</span>
            </span>
          </div>
        ) : (
          <button className="session-open-button" onClick={() => onOpen(session)} aria-pressed={isOpen} {...renameTriggers(() => setIsRenaming(true))}>
            <StatusDot state={session.state} />
            <span className="session-text">
              <span className={`session-title ${session.name ? "" : "unnamed"}`}>{displayName(session)}</span>
              <span className="session-meta">{details}</span>
            </span>
          </button>
        )}
        {isStopped && !isCommand && (
          <button className="link-button" onClick={() => onResume(session)}>
            Resume
          </button>
        )}
        <button className="icon-button" onClick={() => onDismiss(session)} aria-label={`${isStopped ? "Remove" : "Stop and remove"} ${displayName(session)} in ${session.project_name}`}>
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
