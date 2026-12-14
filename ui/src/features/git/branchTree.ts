import type { GitBranch } from "../../shared/api/types";

export interface BranchNode {
  /** Path of folders down to this node, for example "feature/login". */
  path: string;
  name: string;
  branch?: GitBranch;
  children: BranchNode[];
}

/** Groups branches by the text before each slash, as WebStorm does: feature/a and feature/b sit under "feature". */
export function buildBranchTree(branches: GitBranch[]): BranchNode[] {
  const root: BranchNode = { path: "", name: "", children: [] };
  for (const branch of branches) {
    let node = root;
    const parts = branch.name.split("/");
    parts.forEach((part, index) => {
      const path = parts.slice(0, index + 1).join("/");
      let child = node.children.find((c) => c.name === part);
      if (!child) {
        child = { path, name: part, children: [] };
        node.children.push(child);
      }
      if (index === parts.length - 1) child.branch = branch;
      node = child;
    });
  }
  return sortNodes(root.children);
}

/** Folders first, then branches, each alphabetical. */
function sortNodes(nodes: BranchNode[]): BranchNode[] {
  return nodes
    .map((node) => ({ ...node, children: sortNodes(node.children) }))
    .sort((a, b) => Number(b.children.length > 0) - Number(a.children.length > 0) || a.name.localeCompare(b.name));
}

export function countBranches(node: BranchNode): number {
  return (node.branch ? 1 : 0) + node.children.reduce((sum, child) => sum + countBranches(child), 0);
}

export function hasCurrent(node: BranchNode): boolean {
  return node.branch?.current === true || node.children.some(hasCurrent);
}

/** Keeps only branches whose full name contains the text. */
export function filterBranches(branches: GitBranch[], text: string): GitBranch[] {
  const needle = text.trim().toLowerCase();
  return needle ? branches.filter((b) => b.name.toLowerCase().includes(needle)) : branches;
}

/** The branch "back to main" goes to: a local main or master, else a remote one to track. */
export function mainBranch(branches: GitBranch[]): GitBranch | undefined {
  for (const name of ["main", "master"]) {
    const local = branches.find((b) => !b.remote && b.name === name);
    if (local) return local;
  }
  return branches.find((b) => b.remote && /^[^/]+\/(main|master)$/.test(b.name));
}
