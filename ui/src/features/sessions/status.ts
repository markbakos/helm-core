import type { Session, SessionState } from "../../shared/api/types";

export const STATE_LABEL: Record<SessionState, string> = {
  idle: "Ready",
  working: "Working",
  needs_you: "Needs you",
  done: "Done",
  stopped: "Stopped",
};

export function formatDuration(totalSeconds: number): string {
  if (totalSeconds < 60) return `${totalSeconds}s`;
  const minutes = Math.floor(totalSeconds / 60);
  if (minutes < 60) return `${minutes}m`;
  return `${Math.floor(minutes / 60)}h ${minutes % 60}m`;
}

export function needsYou(sessions: Session[]): Session[] {
  return sessions.filter((session) => session.state === "needs_you");
}

export interface ProjectGroup {
  projectId: string;
  name: string;
  sessions: Session[];
}

/** Groups sessions under their project, newest first; projects stay alphabetical so rows never jump. The "needs you" queue handles urgency. */
export function groupByProject(sessions: Session[]): ProjectGroup[] {
  const groups = new Map<string, ProjectGroup>();
  for (const session of [...sessions].sort((a, b) => b.started_ms - a.started_ms)) {
    const group = groups.get(session.project_id) ?? { projectId: session.project_id, name: session.project_name, sessions: [] };
    group.sessions.push(session);
    groups.set(session.project_id, group);
  }
  return [...groups.values()].sort((a, b) => a.name.localeCompare(b.name));
}
