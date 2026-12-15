import { useState } from "react";
import { errorMessage } from "../../shared/api/client";
import type { Project } from "../../shared/api/types";
import { isStringArray, usePersistentState } from "../../shared/hooks/usePersistentState";
import { ProjectGitSummary } from "../git/ProjectGitSummary";
import { tagStyle } from "../../shared/lib/color";
import { ColorPicker } from "../../shared/ui/ColorPicker";
import { addGroup, colorGroup, colorProject, moveProject, removeGroup } from "./projectsApi";

interface Props {
  projects: Project[];
  groups: string[];
  groupColors: Record<string, string>;
  selectedId: string;
  onSelect: (id: string) => void;
  onChanged: () => void;
}

const NO_SECTION = "";

/** The project list in sections you make yourself; drag a project onto a section to file it there. */
export function ProjectList({ projects, groups, groupColors, selectedId, onSelect, onChanged }: Props) {
  const [collapsed, setCollapsed] = usePersistentState<string[]>("helm-core.collapsed-sections", [], isStringArray);
  const [dragId, setDragId] = useState<string | null>(null);
  const [overSection, setOverSection] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const createSection = (): string | null => {
    const name = window.prompt("Name of the new section:")?.trim();
    return name || null;
  };

  const handleDrop = (section: string | "new") => {
    const id = dragId;
    setDragId(null);
    setOverSection(null);
    if (!id) return;
    if (section === "new") {
      const name = createSection();
      if (name) void run(async () => { await addGroup(name); await moveProject(id, name); });
      return;
    }
    if (projects.find((p) => p.id === id)?.group !== (section || undefined)) void run(() => moveProject(id, section));
  };

  const sections = [...groups, NO_SECTION];
  const hasGroups = groups.length > 0;

  return (
    <nav className="git-projects" aria-label="Projects">
      {error && <p role="alert" className="error">{error}</p>}
      {sections.map((section) => {
        const members = projects.filter((p) => (p.group ?? NO_SECTION) === section);
        if (section === NO_SECTION && hasGroups && members.length === 0 && dragId === null) return null;
        const isCollapsed = collapsed.includes(section);
        const title = section === NO_SECTION ? (hasGroups ? "No section" : "Projects") : section;
        return (
          <section key={section || "none"} className={`project-section ${overSection === section ? "drop-target" : ""}`} onDragOver={(event) => { if (dragId) { event.preventDefault(); setOverSection(section); } }} onDragLeave={() => setOverSection((current) => (current === section ? null : current))} onDrop={(event) => { event.preventDefault(); handleDrop(section); }}>
            <header className="project-section-head tagged" style={tagStyle(groupColors[section])}>
              <button className="link-button" aria-expanded={!isCollapsed} onClick={() => setCollapsed((all) => (isCollapsed ? all.filter((s) => s !== section) : [...all, section]))}>
                <span aria-hidden="true">{isCollapsed ? "▸" : "▾"}</span> {title} <span className="muted">{members.length}</span>
              </button>
              {section !== NO_SECTION && (
                <span className="project-section-tools">
                  <ColorPicker value={groupColors[section]} label={`Colour of section ${section}`} onChange={(color) => void run(() => colorGroup(section, color))} />
                <button className="icon-button" aria-label={`Delete section ${section}`} title="Delete section (its projects stay)" onClick={() => { if (window.confirm(`Delete the section “${section}”? Its projects stay, unsorted.`)) void run(() => removeGroup(section)); }}>
                  ×
                </button>
                </span>
              )}
            </header>
            {!isCollapsed && (
              <ul>
                {members.map((p) => (
                  <li key={p.id} draggable onDragStart={(event) => { event.dataTransfer.setData("text/plain", p.id); event.dataTransfer.effectAllowed = "move"; setDragId(p.id); }} onDragEnd={() => { setDragId(null); setOverSection(null); }}>
                    <span className="project-tile tagged" style={tagStyle(p.color ?? groupColors[section])}>
                      <button className="git-project" aria-current={p.id === selectedId ? "true" : undefined} onClick={() => onSelect(p.id)}>
                        <ProjectGitSummary project={p} />
                      </button>
                      <ColorPicker value={p.color} label={`Colour of ${p.name}`} onChange={(color) => void run(() => colorProject(p.id, color))} />
                    </span>
                  </li>
                ))}
                {members.length === 0 && <li className="muted project-empty">Drop projects here</li>}
              </ul>
            )}
          </section>
        );
      })}
      <div className={`project-section project-new ${overSection === "new" ? "drop-target" : ""}`} onDragOver={(event) => { if (dragId) { event.preventDefault(); setOverSection("new"); } }} onDragLeave={() => setOverSection((current) => (current === "new" ? null : current))} onDrop={(event) => { event.preventDefault(); handleDrop("new"); }}>
        <button className="link-button" onClick={() => { const name = createSection(); if (name) void run(() => addGroup(name)); }}>
          + New section
        </button>
        {dragId && <span className="muted"> or drop here</span>}
      </div>
    </nav>
  );
}
