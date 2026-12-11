import type { Project } from "../../shared/api/types";
import { useGitStatus } from "./useGitStatus";

/** One line per project in the list: name, branch and whether anything needs attention. */
export function ProjectGitSummary({ project }: { project: Project }) {
  const { status, error } = useGitStatus(project.id, 10000);
  return (
    <span className="git-summary">
      <span className="git-summary-name">{project.name}</span>
      <span className="muted git-summary-detail">
        {error && !status ? "not a git repository" : status ? `${status.branch ?? "detached"}${status.changes.length ? ` · ${status.changes.length} changed` : ""}${status.ahead ? ` · ↑${status.ahead}` : ""}${status.behind ? ` · ↓${status.behind}` : ""}` : "…"}
      </span>
    </span>
  );
}
