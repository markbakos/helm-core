import { useEffect, useState } from "react";
import { errorMessage } from "../shared/api/client";
import { projectColors } from "../shared/lib/color";
import { isBoolean, isNullableString, isStringArray, usePersistentState } from "../shared/hooks/usePersistentState";
import type { Overview, Session } from "../shared/api/types";
import { NewSessionDialog } from "../features/sessions/NewSessionDialog";
import { SessionRail } from "../features/sessions/SessionRail";
import { dismissSession, renameSession, resumeSession } from "../features/sessions/actions";
import { displayName } from "../features/sessions/sessionName";
import { needsYou } from "../features/sessions/status";
import { AgentsView } from "../features/agents/AgentsView";
import { ProjectsView } from "../features/projects/ProjectsView";
import { SetupPanel } from "../features/setup/SetupPanel";
import { nudge, takePlace } from "../features/terminal/arrange";
import { TerminalArea } from "../features/terminal/TerminalArea";

type View = "terminals" | "projects" | "agents" | "setup";
const isView = (value: unknown): value is View => value === "terminals" || value === "projects" || value === "agents" || value === "setup";

interface Props {
  overview: Overview;
  isOffline: boolean;
  onChange: () => void;
}

/** The signed-in screen: session list on the left, terminals or setup on the right. */
export function Workspace({ overview, isOffline, onChange }: Props) {
  const [openIds, setOpenIds] = usePersistentState<string[]>("helm-core.open-terminals", [], isStringArray);
  const [focusedId, setFocusedId] = usePersistentState<string | null>("helm-core.focused-terminal", null, isNullableString);
  const [view, setView] = usePersistentState<View>("helm-core.view", overview.profiles.length === 0 ? "agents" : overview.projects.length === 0 ? "setup" : "terminals", isView);
  const [isRailOpen, setIsRailOpen] = usePersistentState("helm-core.rail-open", false, isBoolean);
  const [isLaunching, setIsLaunching] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const waitingCount = needsYou(overview.sessions).length;
  useEffect(() => {
    document.title = waitingCount > 0 ? `(${waitingCount}) Helm Core` : "Helm Core";
  }, [waitingCount]);

  // Forget terminals whose session no longer exists.
  const knownIds = overview.sessions.map((s) => s.id).join(",");
  useEffect(() => {
    setOpenIds((ids) => ids.filter((id) => knownIds.split(",").includes(id)));
  }, [knownIds]);

  const openSession = (session: Session) => {
    setOpenIds((ids) => (ids.includes(session.id) ? ids : [...ids, session.id]));
    setFocusedId(session.id);
    setView("terminals");
  };

  const showSessions = (shown: Session[]) => {
    if (shown.length === 0) return;
    setOpenIds((ids) => [...ids, ...shown.map((s) => s.id).filter((id) => !ids.includes(id))]);
    setFocusedId(shown[0]?.id ?? null);
    setView("terminals");
  };

  const handleDismiss = async (session: Session) => {
    if (session.state !== "stopped" && !window.confirm(`Stop “${displayName(session)}” in ${session.project_name}?`)) return;
    setError(null);
    try {
      await dismissSession(session.id);
      onChange();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const handleRename = async (session: Session, name: string) => {
    setError(null);
    try {
      await renameSession(session.id, name);
      onChange();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const handleResume = async (session: Session) => {
    setError(null);
    try {
      openSession(await resumeSession(session));
      onChange();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const openSessions = openIds.flatMap((id) => overview.sessions.find((s) => s.id === id) ?? []);
  const colors = projectColors(overview.projects, overview.group_colors);
  const isSetUp = overview.profiles.length > 0 && overview.projects.length > 0;

  return (
    <div className={`app ${isRailOpen ? "app-rail-open" : ""}`}>
      <header className="topbar">
        <button className="rail-toggle" onClick={() => setIsRailOpen((open) => !open)} aria-expanded={isRailOpen} aria-controls="session-rail">
          Sessions
          {waitingCount > 0 && (
            <span className="badge" aria-label={`${waitingCount} need you`}>
              {waitingCount}
            </span>
          )}
        </button>
        <h1>Helm Core</h1>
        <span className="muted">v{overview.version}</span>
        {isOffline && <span className="badge-warning">Daemon not reachable; retrying…</span>}
        <nav className="tabs" aria-label="Views">
          <button aria-current={view === "terminals" ? "page" : undefined} onClick={() => setView("terminals")}>
            Terminals
          </button>
          <button aria-current={view === "projects" ? "page" : undefined} onClick={() => setView("projects")}>
            Projects
          </button>
          <button aria-current={view === "agents" ? "page" : undefined} onClick={() => setView("agents")}>
            Agents
          </button>
          <button aria-current={view === "setup" ? "page" : undefined} onClick={() => setView("setup")}>
            Setup
          </button>
        </nav>
        <button className="primary" onClick={() => setIsLaunching(true)}>
          New session
        </button>
      </header>
      <aside id="session-rail" className="rail" aria-label="Sessions" hidden={!isRailOpen}>
        <SessionRail colors={colors} sessions={overview.sessions} openIds={openIds} onOpen={openSession} onResume={(s) => void handleResume(s)} onDismiss={(s) => void handleDismiss(s)} onRename={(s, name) => void handleRename(s, name)} />
      </aside>
      <main className="stage">
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        {view === "projects" ? (
          <ProjectsView projects={overview.projects} groups={overview.groups} groupColors={overview.group_colors} sessions={overview.sessions} onShowSessions={showSessions} onOpenSession={openSession} onChanged={onChange} />
        ) : view === "agents" ? (
          <AgentsView profiles={overview.profiles} onOpenSession={openSession} onChanged={onChange} />
        ) : view === "setup" ? (
          <>
            {!isSetUp && <p className="hint">To start: add a profile in Agents, add a project here, then choose “New session”.</p>}
            <SetupPanel overview={overview} onChange={onChange} />
          </>
        ) : (
          <TerminalArea colors={colors} sessions={openSessions} focusedId={focusedId} onShowSessions={() => setIsRailOpen(true)} onRename={(s, name) => void handleRename(s, name)} onMove={(from, to) => setOpenIds((ids) => takePlace(ids, from, to))} onNudge={(id, step) => setOpenIds((ids) => nudge(ids, id, step))} onHide={(s) => setOpenIds((ids) => ids.filter((id) => id !== s.id))} />
        )}
      </main>
      <NewSessionDialog isOpen={isLaunching} overview={overview} onClose={() => setIsLaunching(false)} onStarted={(session) => { openSession(session); onChange(); }} />
    </div>
  );
}
