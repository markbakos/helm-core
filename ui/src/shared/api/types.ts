/** The tools a profile can belong to. */
export type AgentHarness = "claude" | "codex";
/** What a session runs: an agent, or a project command. */
export type Harness = AgentHarness | "task";
export type Mode = "new" | "continue" | "pick" | "resume";
export type SessionState = "idle" | "working" | "needs_you" | "done" | "stopped";

export interface Project {
  id: string;
  name: string;
  path: string;
  profile?: string;
  muted: boolean;
  /** Colour tag, `#rrggbb`. */
  color?: string;
  /** The section of the project list it is filed under. */
  group?: string;
  scripts?: Script[];
}

export interface ScriptStep {
  command: string;
  stop?: string;
  delay_secs: number;
}

export interface Script {
  /** Empty for one that has not been saved yet. */
  id: string;
  name: string;
  steps: ScriptStep[];
}

export interface Profile {
  id: string;
  name: string;
  harness: AgentHarness;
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
  /** Set for a project command: which script and which of its commands. */
  script?: { id: string; step: number };
  state: SessionState;
  state_secs: number;
  subagents: SubAgent[];
  exit_code: number | null;
  restored: boolean;
}

export interface Overview {
  version: string;
  settings: { notifications: boolean };
  groups: string[];
  group_colors: Record<string, string>;
  projects: Project[];
  profiles: Profile[];
  sessions: Session[];
}

export interface Candidate {
  harness: AgentHarness;
  dir: string;
  name: string;
}

export interface FolderEntry {
  name: string;
  path: string;
  git: boolean;
  harness: AgentHarness | null;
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
