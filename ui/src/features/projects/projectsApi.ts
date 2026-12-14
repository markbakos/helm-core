import { api } from "../../shared/api/client";

export const addGroup = (name: string) => api<string[]>("/groups", { method: "POST", body: { name } });

export const removeGroup = (name: string) => api<string[]>(`/groups/${encodeURIComponent(name)}`, { method: "DELETE" });

/** An empty section takes the project out of its section. */
export const moveProject = (projectId: string, group: string) => api(`/projects/${projectId}`, { method: "PATCH", body: { group } });

/** An empty colour clears it. */
export const colorProject = (projectId: string, color: string) => api(`/projects/${projectId}`, { method: "PATCH", body: { color } });

export const colorGroup = (name: string, color: string) => api(`/groups/${encodeURIComponent(name)}/color`, { method: "PUT", body: { color } });
