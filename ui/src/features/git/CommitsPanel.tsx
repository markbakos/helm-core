import { useEffect, useState } from "react";
import { errorMessage } from "../../shared/api/client";
import type { GitCommit, GitCommitFile } from "../../shared/api/types";
import { fetchCommitFiles } from "./gitApi";

interface Props {
  projectId: string;
  commits: GitCommit[];
  selected: { commit: string; path: string } | null;
  onSelect: (commit: string, path: string) => void;
}

function ago(seconds: number): string {
  const diff = Math.max(0, Date.now() / 1000 - seconds);
  if (diff < 3600) return `${Math.max(1, Math.round(diff / 60))} min ago`;
  if (diff < 86400) return `${Math.round(diff / 3600)} h ago`;
  return `${Math.round(diff / 86400)} d ago`;
}

/** Commits that have not been pushed yet; open one to see its files. */
export function CommitsPanel({ projectId, commits, selected, onSelect }: Props) {
  const [openId, setOpenId] = useState<string | null>(null);
  const [files, setFiles] = useState<GitCommitFile[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!openId) return;
    const controller = new AbortController();
    fetchCommitFiles(projectId, openId, controller.signal)
      .then((next) => {
        setFiles(next);
        setError(null);
      })
      .catch((failure: unknown) => {
        if (!controller.signal.aborted) setError(errorMessage(failure));
      });
    return () => controller.abort();
  }, [projectId, openId]);

  return (
    <section aria-labelledby="unpushed-heading" className="git-panel">
      <h3 id="unpushed-heading">Unpushed commits ({commits.length})</h3>
      {commits.length === 0 ? (
        <p className="muted">Everything is pushed.</p>
      ) : (
        <ul className="commit-list">
          {commits.map((commit) => (
            <li key={commit.id}>
              <button className="commit-row" aria-expanded={openId === commit.id} onClick={() => setOpenId((current) => (current === commit.id ? null : commit.id))}>
                <span className="commit-subject">{commit.subject}</span>
                <span className="muted">
                  {commit.id.slice(0, 7)} · {commit.author} · {ago(commit.when)}
                </span>
              </button>
              {openId === commit.id && (
                <ul className="commit-files">
                  {error && <li role="alert" className="error">{error}</li>}
                  {files.map((file) => (
                    <li key={file.path}>
                      <button className={`change-name ${selected?.commit === commit.id && selected.path === file.path ? "change-selected" : ""}`} onClick={() => onSelect(commit.id, file.path)}>
                        <span className="kind">{file.status}</span>
                        <span className="change-path">{file.path}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
