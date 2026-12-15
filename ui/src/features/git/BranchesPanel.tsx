import { useEffect, useState, type ReactNode } from "react";
import { isBoolean, isBooleanRecord, isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { ApiError, errorMessage } from "../../shared/api/client";
import type { GitBranch, GitStatus } from "../../shared/api/types";
import { buildBranchTree, countBranches, filterBranches, hasCurrent, mainBranch, type BranchNode } from "./branchTree";
import { checkoutBranch, createBranch, deleteBranch, fetchBranches, renameBranch } from "./gitApi";

interface Props {
  projectId: string;
  status: GitStatus;
  /** Changes when the repository changed, so the list reloads. */
  refreshKey: string;
  onChanged: () => void;
}

/** Local and remote branches: switch, create, rename and delete. */
export function BranchesPanel({ projectId, status, refreshKey, onChanged }: Props) {
  const [branches, setBranches] = useState<GitBranch[]>([]);
  const [isCreating, setIsCreating] = usePersistentState(`helm-core.branch-creating.${projectId}`, false, isBoolean);
  const [newName, setNewName] = usePersistentState(`helm-core.branch-new-name.${projectId}`, "", isString);
  const [start, setStart] = usePersistentState(`helm-core.branch-start.${projectId}`, "", isString);
  const [version, setVersion] = useState(0);
  const [isBusy, setIsBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = usePersistentState(`helm-core.branch-search.${projectId}`, "", isString);
  // Folders the owner toggled; the one holding the current branch starts open, the rest closed.
  const [toggled, setToggled] = usePersistentState<Record<string, boolean>>(`helm-core.branch-folders.${projectId}`, {}, isBooleanRecord);

  useEffect(() => {
    const controller = new AbortController();
    fetchBranches(projectId, controller.signal)
      .then(setBranches)
      .catch(() => undefined);
    return () => controller.abort();
  }, [projectId, refreshKey, version]);

  const run = async (action: () => Promise<unknown>) => {
    setIsBusy(true);
    setError(null);
    try {
      await action();
      // The panel reloads itself: some actions (renaming another branch) leave the project's status unchanged.
      setVersion((value) => value + 1);
      onChanged();
      return true;
    } catch (failure) {
      setError(errorMessage(failure));
      return false;
    } finally {
      setIsBusy(false);
    }
  };

  const switchTo = (branch: GitBranch) => {
    if (status.changes.length > 0 && !window.confirm(`You have ${status.changes.length} uncommitted change${status.changes.length === 1 ? "" : "s"}. They come with you to “${branch.name}” unless they conflict, in which case git refuses and nothing is lost.\n\nSwitch?`)) return;
    void run(() => checkoutBranch(projectId, branch.name, branch.remote));
  };

  const create = async () => {
    const chosen = branches.find((branch) => branch.name === start);
    const created = await run(() => createBranch(projectId, newName.trim(), chosen ? { name: chosen.name, remote: chosen.remote } : undefined));
    if (created) {
      setIsCreating(false);
      setNewName("");
      setStart("");
    }
  };

  const rename = (branch: GitBranch) => {
    const to = window.prompt(`Rename “${branch.name}” to:`, branch.name)?.trim();
    if (to && to !== branch.name) void run(() => renameBranch(projectId, branch.name, to));
  };

  const remove = (branch: GitBranch) => {
    if (!window.confirm(`Delete the branch “${branch.name}”?`)) return;
    void run(async () => {
      try {
        await deleteBranch(projectId, branch.name, false);
      } catch (failure) {
        // Git only refuses an unmerged branch; ask again before throwing its commits away.
        if (!(failure instanceof ApiError && failure.status === 409)) throw failure;
        if (!window.confirm(`“${branch.name}” has commits that are not merged anywhere else. Delete it anyway? Those commits become hard to find.`)) return;
        await deleteBranch(projectId, branch.name, true);
      }
    });
  };

  const main = mainBranch(branches);
  const visible = filterBranches(branches, search);
  const isSearching = search.trim() !== "";
  const groups = [
    { title: "Local", scope: "l:", tree: buildBranchTree(visible.filter((b) => !b.remote)) },
    { title: "Remote", scope: "r:", tree: buildBranchTree(visible.filter((b) => b.remote)) },
  ].filter((group) => group.tree.length > 0);

  const isOpen = (node: BranchNode, scope: string) => isSearching || (toggled[`${scope}${node.path}`] ?? hasCurrent(node));

  const renderNode = (node: BranchNode, depth: number, scope: string): ReactNode => {
    const branch = node.branch;
    const indent = { paddingLeft: `${depth * 14}px` };
    if (branch && node.children.length === 0) {
      return (
        <li key={`${branch.remote}-${branch.name}`} aria-current={branch.current ? "true" : undefined} style={indent}>
          <button className="branch-switch" disabled={isBusy || branch.current} onClick={() => switchTo(branch)} title={branch.current ? "Current branch" : `Switch to ${branch.name}`}>
            <span className="branch-name">
              {branch.current ? "● " : ""}
              {node.name}
            </span>
            <span className="muted">{branch.remote ? "" : branch.upstream ? `${branch.ahead ? `↑${branch.ahead} ` : ""}${branch.behind ? `↓${branch.behind}` : ""}` : "not pushed"}</span>
          </button>
          {!branch.remote && (
            <>
              <button className="icon-button" disabled={isBusy} onClick={() => rename(branch)} aria-label={`Rename ${branch.name}`} title="Rename">
                ✎
              </button>
              <button className="icon-button" disabled={isBusy || branch.current} onClick={() => remove(branch)} aria-label={`Delete ${branch.name}`} title={branch.current ? "Switch away first" : "Delete"}>
                ×
              </button>
            </>
          )}
        </li>
      );
    }
    const open = isOpen(node, scope);
    return (
      <li key={`${scope}${node.path}`} className="branch-folder" style={indent}>
        <button className="branch-folder-toggle" aria-expanded={open} onClick={() => setToggled((current) => ({ ...current, [`${scope}${node.path}`]: !open }))}>
          <span aria-hidden="true">{open ? "▾" : "▸"}</span> {node.name} <span className="muted">{countBranches(node)}</span>
        </button>
        {open && <ul className="branch-list">{node.children.map((child) => renderNode(child, depth + 1, scope))}</ul>}
      </li>
    );
  };

  return (
    <section aria-labelledby="branches-heading" className="git-panel">
      <div className="git-panel-head">
        <h3 id="branches-heading">Branches ({branches.length})</h3>
        <button className="link-button" onClick={() => setIsCreating((open) => !open)} aria-expanded={isCreating}>
          New branch…
        </button>
      </div>
      {isCreating && (
        <form
          className="branch-form"
          onSubmit={(event) => {
            event.preventDefault();
            void create();
          }}
        >
          <label>
            Name
            <input value={newName} onChange={(event) => setNewName(event.target.value)} placeholder="feature/my-change" autoFocus required />
          </label>
          <label>
            Start from
            <select value={start} onChange={(event) => setStart(event.target.value)}>
              <option value="">Current ({status.branch ?? "detached HEAD"})</option>
              {branches.map((branch) => (
                <option key={`${branch.remote}-${branch.name}`} value={branch.name}>
                  {branch.name}
                </option>
              ))}
            </select>
          </label>
          <button type="submit" className="primary" disabled={isBusy || newName.trim() === ""}>
            Create and switch
          </button>
        </form>
      )}
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <div className="branch-tools">
        <input type="search" value={search} onChange={(event) => setSearch(event.target.value)} placeholder="Search branches" aria-label="Search branches" />
        {main && !main.current && (
          <button disabled={isBusy} onClick={() => switchTo(main)} title={`Switch to ${main.name}`}>
            Back to {main.name.replace(/^[^/]+\//, "")}
          </button>
        )}
      </div>
      {groups.map(({ title, scope, tree }) => (
        <div key={title}>
          <h4 className="branch-group-title">{title}</h4>
          <ul className="branch-list">{tree.map((node) => renderNode(node, 0, scope))}</ul>
        </div>
      ))}
      {visible.length === 0 && <p className="muted">{search ? "No branch matches." : "No branches."}</p>}
    </section>
  );
}
