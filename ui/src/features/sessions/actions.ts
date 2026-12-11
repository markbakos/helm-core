import { api } from "../../shared/api/client";
import type { Mode, Session } from "../../shared/api/types";

export function startSession(projectId: string, profileId: string | undefined, mode: Mode, name?: string | null): Promise<Session> {
  return api<Session>("/sessions", { method: "POST", body: { project_id: projectId, profile_id: profileId, mode, name } });
}

/** An empty name clears it, so the session shows as unnamed again. */
export function renameSession(id: string, name: string): Promise<Session> {
  return api<Session>(`/sessions/${id}`, { method: "PATCH", body: { name } });
}

export function dismissSession(id: string): Promise<void> {
  return api(`/sessions/${id}`, { method: "DELETE" });
}

/** Brings a stopped session back with the tool's own "continue" and forgets the stopped one. */
export async function resumeSession(stopped: Session): Promise<Session> {
  const resumed = await startSession(stopped.project_id, stopped.profile_id, "continue", stopped.name);
  await dismissSession(stopped.id);
  return resumed;
}
