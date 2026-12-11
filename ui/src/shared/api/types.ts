export type Harness = "claude" | "codex";
export type Mode = "new" | "continue" | "pick" | "resume";
export type SessionState = "idle" | "working" | "needs_you" | "done" | "stopped";

export interface Project {
  id: string;
  name: string;
  path: string;
  profile?: string;
  muted: boolean;
}

export interface Profile {
  id: string;
  name: string;
  harness: Harness;
  dir: string;
}

export interface SubAgent {
  id: string;
  kind: string;
  running_secs: number;
}

export interface Session {
  id: string;
  project_id: string;
  project_name: string;
  profile_id: string;
  profile_name: string;
  harness: Harness;
  mode: Mode;
  started_ms: number;
  name: string | null;
  conversation: string | null;
  state: SessionState;
  state_secs: number;
  subagents: SubAgent[];
  exit_code: number | null;
  restored: boolean;
}

export interface Overview {
  version: string;
  settings: { notifications: boolean };
  projects: Project[];
  profiles: Profile[];
  sessions: Session[];
}

export interface Candidate {
  harness: Harness;
  dir: string;
  name: string;
}

export interface FolderEntry {
  name: string;
  path: string;
  git: boolean;
  harness: Harness | null;
}

export interface FolderListing {
  path: string;
  parent: string | null;
  entries: FolderEntry[];
  truncated: boolean;
}

export type ChangeKind = "added" | "modified" | "deleted" | "renamed" | "untracked" | "conflicted";

export interface GitChange {
  path: string;
  from: string | null;
  kind: ChangeKind;
  staged: boolean;
}

export interface GitCommit {
  id: string;
  author: string;
  when: number;
  subject: string;
}

export interface GitStatus {
  branch: string | null;
  head: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  changes: GitChange[];
  unpushed: GitCommit[];
  no_remote: boolean;
  agent_working: boolean;
}

export interface GitBranch {
  name: string;
  current: boolean;
  remote: boolean;
  upstream: string | null;
  ahead: number;
  behind: number;
}

export interface GitDiff {
  text: string;
  truncated: boolean;
}

export interface GitCommitFile {
  status: string;
  path: string;
}
