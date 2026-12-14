import { api } from "../../shared/api/client";
import type { Script } from "../../shared/api/types";

/** Replaces the project's whole list; the daemon checks it and gives new scripts their ids. */
export function saveScripts(projectId: string, scripts: Script[]): Promise<Script[]> {
  return api<Script[]>(`/projects/${projectId}/scripts`, { method: "PUT", body: scripts });
}

export function startScript(projectId: string, scriptId: string): Promise<void> {
  return api(`/projects/${projectId}/scripts/${scriptId}/start`, { method: "POST" });
}

export function stopScript(projectId: string, scriptId: string): Promise<void> {
  return api(`/projects/${projectId}/scripts/${scriptId}/stop`, { method: "POST" });
}
