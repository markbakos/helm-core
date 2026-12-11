import { useEffect, useState } from "react";
import type { GitBranch } from "../../shared/api/types";
import { fetchBranches } from "./gitApi";

interface Props {
  projectId: string;
  /** Changes when the repository changed, so the list reloads. */
  refreshKey: string;
}

/** Local branches. Read-only for now: switching branches comes in the next step. */
export function BranchesPanel({ projectId, refreshKey }: Props) {
  const [branches, setBranches] = useState<GitBranch[]>([]);

  useEffect(() => {
    const controller = new AbortController();
    fetchBranches(projectId, controller.signal)
      .then(setBranches)
      .catch(() => undefined);
    return () => controller.abort();
  }, [projectId, refreshKey]);

  return (
    <section aria-labelledby="branches-heading" className="git-panel">
      <h3 id="branches-heading">Branches ({branches.length})</h3>
      <ul className="branch-list">
        {branches.map((branch) => (
          <li key={branch.name} aria-current={branch.current ? "true" : undefined}>
            <span className="branch-name">{branch.current ? "● " : ""}{branch.name}</span>
            <span className="muted">
              {branch.upstream ? `${branch.upstream}${branch.ahead ? ` · ↑${branch.ahead}` : ""}${branch.behind ? ` · ↓${branch.behind}` : ""}` : "not pushed"}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}
