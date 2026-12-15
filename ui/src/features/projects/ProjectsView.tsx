import { useState } from "react";
import { isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { errorMessage } from "../../shared/api/client";
import type { Project, Session } from "../../shared/api/types";
import { projectColors, tagStyle } from "../../shared/lib/color";
import { ProjectGit } from "../git/GitView";
import { ScriptsPanel } from "../scripts/ScriptsPanel";
import { ProjectList } from "./ProjectList";
import { moveProject, openProjectFolder, projectTerminal } from "./projectsApi";

interface Props {
  projects: Project[];
  groups: string[];
  groupColors: Record<string, string>;
  sessions: Session[];
  onShowSessions: (sessions: Session[]) => void;
  onOpenSession: (session: Session) => void;
  onChanged: () => void;
}

type Tab = "git" | "commands";

/** The Projects tab: the sectioned project list, and for the chosen project its git workbench and its commands. */
export function ProjectsView({ projects, groups, groupColors, sessions, onShowSessions, onOpenSession, onChanged }: Props) {
  const [projectId, setProjectId] = usePersistentState<string>("helm-core.project", projects[0]?.id ?? "", isString);
  const [tab, setTab] = usePersistentState<Tab>("helm-core.project-tab", "git", (v): v is Tab => v === "git" || v === "commands");
  const [error, setError] = useState<string | null>(null);
  const project = projects.find((p) => p.id === projectId) ?? projects[0] ?? null;

  if (!project) return <p className="muted">Add a project in Setup to see it here.</p>;

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const handleSection = (group: string) => run(() => moveProject(project.id, group));

  return (
    <div className="git-view">
      <ProjectList projects={projects} groups={groups} groupColors={groupColors} selectedId={project.id} onSelect={setProjectId} onChanged={onChanged} />
      <div className="project-detail">
        <header className="project-head">
          <h2 className="tagged" style={tagStyle(projectColors(projects, groupColors)[project.id])}>{project.name}</h2>
          <div role="tablist" aria-label="Project" className="subtabs">
            <button role="tab" aria-selected={tab === "git"} onClick={() => setTab("git")}>
              Git
            </button>
            <button role="tab" aria-selected={tab === "commands"} onClick={() => setTab("commands")}>
              Commands{(project.scripts?.length ?? 0) > 0 ? ` (${project.scripts?.length})` : ""}
            </button>
          </div>
          <span className="project-actions">
            <button onClick={() => void run(() => openProjectFolder(project.id))}>Open folder</button>
            <button onClick={() => void run(async () => onOpenSession(await projectTerminal(project.id)))} title="A terminal in this project's folder">
              Terminal
            </button>
          </span>
          {groups.length > 0 && (
            <label className="project-section-select">
              Section
              <select value={project.group ?? ""} onChange={(event) => void handleSection(event.target.value)}>
                <option value="">No section</option>
                {groups.map((g) => (
                  <option key={g} value={g}>
                    {g}
                  </option>
                ))}
              </select>
            </label>
          )}
        </header>
        {error && <p role="alert" className="error">{error}</p>}
        {tab === "git" ? <ProjectGit key={project.id} project={project} /> : <ScriptsPanel key={project.id} project={project} sessions={sessions} onShow={onShowSessions} onChanged={onChanged} />}
      </div>
    </div>
  );
}
