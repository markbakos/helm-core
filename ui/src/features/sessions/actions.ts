import { api } from "../../shared/api/client";
import type { Mode, Session } from "../../shared/api/types";

export function startSession(projectId: string, profileId: string | undefined, mode: Mode): Promise<Session> {
  return api<Session>("/sessions", { method: "POST", body: { project_id: projectId, profile_id: profileId, mode } });
}

export function dismissSession(id: string): Promise<void> {
  return api(`/sessions/${id}`, { method: "DELETE" });
}

/** Brings a stopped session back with the tool's own "continue" and forgets the stopped one. */
export async function resumeSession(stopped: Session): Promise<Session> {
  const resumed = await startSession(stopped.project_id, stopped.profile_id, "continue");
  await dismissSession(stopped.id);
  return resumed;
}
