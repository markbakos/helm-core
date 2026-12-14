import { api } from "../../shared/api/client";
import type { GitBranch, GitCommitFile, GitDiff, GitStatus } from "../../shared/api/types";

const base = (projectId: string) => `/projects/${encodeURIComponent(projectId)}/git`;

export const fetchStatus = (projectId: string, signal?: AbortSignal) => api<GitStatus>(base(projectId), { signal });

export const fetchBranches = (projectId: string, signal?: AbortSignal) => api<GitBranch[]>(`${base(projectId)}/branches`, { signal });

export const fetchCommitFiles = (projectId: string, commit: string, signal?: AbortSignal) => api<GitCommitFile[]>(`${base(projectId)}/commits/${commit}`, { signal });

export const fetchDiff = (projectId: string, path: string, commit?: string, signal?: AbortSignal) => {
  const query = new URLSearchParams({ path });
  if (commit) query.set("commit", commit);
  return api<GitDiff>(`${base(projectId)}/diff?${query}`, { signal });
};

/** Commits exactly the listed files. `pushError` is set when the commit worked but the push did not. */
export const commitFiles = (projectId: string, message: string, paths: string[], options: { amend: boolean; push: boolean }) =>
  api<{ push_error: string | null }>(`${base(projectId)}/commit`, { method: "POST", body: { message, paths, ...options } });

export const pushBranch = (projectId: string) => api<{ output: string }>(`${base(projectId)}/push`, { method: "POST" });
export const fetchRemote = (projectId: string) => api(`${base(projectId)}/fetch`, { method: "POST" });
export const pullBranch = (projectId: string) => api(`${base(projectId)}/pull`, { method: "POST" });
export const discardChange = (projectId: string, path: string) => api<{ backup: string }>(`${base(projectId)}/discard`, { method: "POST", body: { path } });

export const checkoutBranch = (projectId: string, branch: string, remote: boolean) => api(`${base(projectId)}/checkout`, { method: "POST", body: { branch, remote } });

export const createBranch = (projectId: string, name: string, start?: { name: string; remote: boolean }) =>
  api(`${base(projectId)}/branches`, { method: "POST", body: { name, start: start?.name, start_is_remote: start?.remote ?? false } });

export const renameBranch = (projectId: string, from: string, to: string) => api(`${base(projectId)}/branches/rename`, { method: "POST", body: { from, to } });

export const deleteBranch = (projectId: string, name: string, force: boolean) => api(`${base(projectId)}/branches/delete`, { method: "POST", body: { name, force } });

/** Takes the branch back to just before `commit`, keeping the work: staged (soft) or as plain changes. */
export const undoCommits = (projectId: string, commit: string, soft: boolean) => api(`${base(projectId)}/undo`, { method: "POST", body: { commit, soft } });

export const ignorePath = (projectId: string, path: string, scope: "file" | "folder") => api<{ pattern: string }>(`${base(projectId)}/ignore`, { method: "POST", body: { path, scope } });
