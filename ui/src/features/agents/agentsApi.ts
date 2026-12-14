import { api } from "../../shared/api/client";
import type { AgentHarness, Profile, Session } from "../../shared/api/types";

export interface Instructions {
  path: string;
  exists: boolean;
  text: string;
  /** Sent back when saving so a change made elsewhere in the meantime is not overwritten. */
  modified_ms: number | null;
}

export interface McpServer {
  name: string;
  kind: "stdio" | "http";
  detail: string;
}

export interface NewMcpServer {
  name: string;
  url?: string;
  command?: string;
  env: string[];
}

const profilePath = (id: string) => `/profiles/${encodeURIComponent(id)}`;

/** Makes the folder (in the default place when none is given) and registers it. */
export const createProfile = (name: string, harness: AgentHarness, dir?: string) => api<Profile>("/profiles/create", { method: "POST", body: { name, harness, dir: dir || undefined } });

export const addProfile = (dir: string, harness?: AgentHarness) => api<Profile>("/profiles", { method: "POST", body: { dir, harness } });

export const removeProfile = (id: string) => api(profilePath(id), { method: "DELETE" });

export const fetchInstructions = (id: string, signal?: AbortSignal) => api<Instructions>(`${profilePath(id)}/instructions`, { signal });

export const saveInstructions = (id: string, text: string, modifiedMs: number | null) => api<{ modified_ms: number | null }>(`${profilePath(id)}/instructions`, { method: "PUT", body: { text, modified_ms: modifiedMs } });

export const fetchMcpServers = (id: string, signal?: AbortSignal) => api<McpServer[]>(`${profilePath(id)}/mcp`, { signal });

export const addMcpServer = (id: string, server: NewMcpServer) => api(`${profilePath(id)}/mcp`, { method: "POST", body: server });

export const removeMcpServer = (id: string, name: string) => api(`${profilePath(id)}/mcp/${encodeURIComponent(name)}`, { method: "DELETE" });

export const openProfileFolder = (id: string) => api(`${profilePath(id)}/open`, { method: "POST" });

/** A shell in the profile's folder with its settings selected, or the tool's own sign-in. */
export const profileTerminal = (id: string, login: boolean) => api<Session>(`${profilePath(id)}/terminal`, { method: "POST", body: { login } });
