import { useState } from "react";
import { errorMessage } from "../../shared/api/client";
import type { Project, Session } from "../../shared/api/types";
import { ScriptsPanel } from "../scripts/ScriptsPanel";
import { BranchesPanel } from "./BranchesPanel";
import { ChangesPanel } from "./ChangesPanel";
import { CommitsPanel } from "./CommitsPanel";
import { DiffView, type DiffTarget } from "./DiffView";
import { fetchRemote, pullBranch, pushBranch } from "./gitApi";
import { ProjectGitSummary } from "./ProjectGitSummary";
import { useGitStatus } from "./useGitStatus";

interface Props {
  projects: Project[];
  sessions: Session[];
  onShowSessions: (sessions: Session[]) => void;
  onChanged: () => void;
}

/** The Projects tab: every registered project's git state, and a commit window for the chosen one. */
export function GitView({ projects, sessions, onShowSessions, onChanged }: Props) {
  const [projectId, setProjectId] = useState<string | null>(projects[0]?.id ?? null);
  const project = projects.find((p) => p.id === projectId) ?? projects[0] ?? null;

  if (!project) return <p className="muted">Add a project in Setup to see its git state here.</p>;
  return (
    <div className="git-view">
      <nav className="git-projects" aria-label="Projects">
        <ul>
          {projects.map((p) => (
            <li key={p.id}>
              <button className="git-project" aria-current={p.id === project.id ? "true" : undefined} onClick={() => setProjectId(p.id)}>
                <ProjectGitSummary project={p} />
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <div className="project-detail">
        <ScriptsPanel key={`scripts-${project.id}`} project={project} sessions={sessions} onShow={onShowSessions} onChanged={onChanged} />
        <ProjectGit key={project.id} project={project} />
      </div>
    </div>
  );
}

function ProjectGit({ project }: { project: Project }) {
  const { status, error, reload } = useGitStatus(project.id, 3000);
  const [chosen, setChosen] = useState<DiffTarget | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  const run = async (action: () => Promise<unknown>) => {
    setIsBusy(true);
    setActionError(null);
    try {
      await action();
      reload();
    } catch (failure) {
      setActionError(errorMessage(failure));
    } finally {
      setIsBusy(false);
    }
  };

  if (error && !status) {
    return (
      <div className="git-detail">
        <h2>{project.name}</h2>
        <p role="alert" className="error">
          {error}
        </p>
      </div>
    );
  }
  if (!status) return <div className="git-detail muted">Loading…</div>;

  // A diff stays open only while its file is still a change, or its commit is still unpushed.
  const target = chosen && (chosen.commit ? status.unpushed.some((c) => c.id === chosen.commit) : status.changes.some((c) => c.path === chosen.path)) ? chosen : null;
  const refreshKey = `${status.branch}:${status.head}:${status.upstream}:${status.ahead}:${status.behind}:${status.changes.map((c) => c.path + c.kind).join(",")}`;
  const sync = [status.ahead ? `↑${status.ahead} to push` : "", status.behind ? `↓${status.behind} to pull` : ""].filter(Boolean).join(" · ");

  return (
    <div className="git-detail">
      <header className="git-head">
        <h2>{project.name}</h2>
        <span className="git-branch">{status.branch ?? "detached HEAD"}</span>
        <span className="muted">{status.upstream ? `${status.upstream}${sync ? ` · ${sync}` : " · up to date"}` : status.no_remote ? "no remote" : "no upstream yet"}</span>
        <span className="git-head-actions">
          <button disabled={isBusy} onClick={() => void run(() => fetchRemote(project.id))}>
            Fetch
          </button>
          <button disabled={isBusy || status.behind === 0} onClick={() => void run(() => pullBranch(project.id))} title="Fast-forward only">
            Pull
          </button>
          <button className="primary" disabled={isBusy || (status.ahead === 0 && status.upstream !== null && status.unpushed.length === 0)} onClick={() => void run(() => pushBranch(project.id))}>
            Push
          </button>
        </span>
      </header>
      {status.agent_working && <p className="hint">An agent is working in this project right now; files may change while you commit.</p>}
      {(actionError || error) && (
        <p role="alert" className="error">
          {actionError ?? error}
        </p>
      )}
      <div className="git-columns">
        <div className="git-left">
          <ChangesPanel
            projectId={project.id}
            status={status}
            selectedPath={target && !target.commit ? target.path : null}
            onSelect={(path) => setChosen({ path })}
            onChanged={reload}
          />
          <CommitsPanel projectId={project.id} commits={status.unpushed} selected={target?.commit ? { commit: target.commit, path: target.path } : null} onSelect={(commit, path) => setChosen({ path, commit })} />
          <BranchesPanel projectId={project.id} status={status} refreshKey={refreshKey} onChanged={reload} />
        </div>
        <div className="git-right">
          <DiffView projectId={project.id} target={target} refreshKey={refreshKey} />
        </div>
      </div>
    </div>
  );
}
