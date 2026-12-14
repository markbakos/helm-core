import { api } from "../../shared/api/client";

export const addGroup = (name: string) => api<string[]>("/groups", { method: "POST", body: { name } });

export const removeGroup = (name: string) => api<string[]>(`/groups/${encodeURIComponent(name)}`, { method: "DELETE" });

/** An empty section takes the project out of its section. */
export const moveProject = (projectId: string, group: string) => api(`/projects/${projectId}`, { method: "PATCH", body: { group } });
