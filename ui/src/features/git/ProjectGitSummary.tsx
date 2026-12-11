import type { Project } from "../../shared/api/types";
import { useGitStatus } from "./useGitStatus";

/** One entry per project: name, branch, and chips for what needs doing (changes to commit, commits to push or pull). */
export function ProjectGitSummary({ project }: { project: Project }) {
  const { status, error } = useGitStatus(project.id, 10000);
  if (!status) return <span className="git-summary"><span className="git-summary-name">{project.name}</span><span className="muted git-summary-detail">{error ? "not a git repository" : "…"}</span></span>;
  const toPush = status.unpushed.length;
  const isClean = status.changes.length === 0 && toPush === 0 && status.behind === 0 && !status.no_remote;
  return (
    <span className="git-summary">
      <span className="git-summary-name">{project.name}</span>
      <span className="git-chips">
        <span className="chip chip-branch">{status.branch ?? "detached"}</span>
        {status.changes.length > 0 && <span className="chip chip-changes">{status.changes.length} changed</span>}
        {toPush > 0 && <span className="chip chip-push">{toPush} to push</span>}
        {status.behind > 0 && <span className="chip chip-pull">{status.behind} to pull</span>}
        {status.no_remote && <span className="chip">no remote</span>}
        {isClean && <span className="chip chip-clean">clean</span>}
      </span>
    </span>
  );
}
