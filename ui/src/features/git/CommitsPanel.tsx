import { useEffect, useState } from "react";
import { isNullableString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { errorMessage } from "../../shared/api/client";
import type { GitCommit, GitCommitFile } from "../../shared/api/types";
import { fetchCommitFiles, undoCommits } from "./gitApi";

interface Props {
  projectId: string;
  commits: GitCommit[];
  selected: { commit: string; path: string } | null;
  onSelect: (commit: string, path: string) => void;
  onChanged: () => void;
}

function ago(seconds: number): string {
  const diff = Math.max(0, Date.now() / 1000 - seconds);
  if (diff < 3600) return `${Math.max(1, Math.round(diff / 60))} min ago`;
  if (diff < 86400) return `${Math.round(diff / 3600)} h ago`;
  return `${Math.round(diff / 86400)} d ago`;
}

/** Commits that have not been pushed yet; open one to see its files. */
export function CommitsPanel({ projectId, commits, selected, onSelect, onChanged }: Props) {
  const [openId, setOpenId] = usePersistentState<string | null>(`helm-core.open-commit.${projectId}`, null, isNullableString);
  const [files, setFiles] = useState<GitCommitFile[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [isBusy, setIsBusy] = useState(false);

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

  const copyId = async (commit: GitCommit) => {
    try {
      await navigator.clipboard.writeText(commit.id);
      setNotice(`Copied ${commit.id.slice(0, 7)}.`);
    } catch {
      setNotice(`Could not copy; the id is ${commit.id}`);
    }
  };

  const undo = async (index: number, soft: boolean) => {
    const commit = commits[index];
    if (!commit) return;
    const count = index + 1;
    const where = soft ? "staged, ready to commit again" : "as plain changes, not staged";
    if (!window.confirm(`Undo ${count === 1 ? "this commit" : `these ${count} commits (this one and the newer ones above it)`}?\n\n${commit.subject}\n\nNothing is deleted: the work comes back ${where}.`)) return;
    setIsBusy(true);
    setError(null);
    setNotice(null);
    try {
      await undoCommits(projectId, commit.id, soft);
      setOpenId(null);
      setNotice(`Undone: ${count} commit${count === 1 ? "" : "s"}.`);
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setIsBusy(false);
    }
  };

  return (
    <section aria-labelledby="unpushed-heading" className="git-panel">
      <h3 id="unpushed-heading">Unpushed commits ({commits.length})</h3>
      {error && openId === null && <p role="alert" className="error">{error}</p>}
      {notice && <p role="status" className="hint">{notice}</p>}
      {commits.length === 0 ? (
        <p className="muted">Everything is pushed.</p>
      ) : (
        <ul className="commit-list">
          {commits.map((commit, index) => (
            <li key={commit.id}>
              <button className="commit-row" aria-expanded={openId === commit.id} onClick={() => setOpenId((current) => (current === commit.id ? null : commit.id))}>
                <span className="commit-subject">{commit.subject}</span>
                <span className="muted">
                  {commit.id.slice(0, 7)} · {commit.author} · {ago(commit.when)}
                </span>
              </button>
              {openId === commit.id && (
                <div className="commit-tools">
                  <button className="link-button" onClick={() => void copyId(commit)}>
                    Copy ID
                  </button>
                  <button className="link-button" disabled={isBusy} onClick={() => void undo(index, true)} title="Move the branch back before this commit; its work stays staged">
                    Undo (keep staged)
                  </button>
                  <button className="link-button" disabled={isBusy} onClick={() => void undo(index, false)} title="Move the branch back before this commit; its work stays as plain changes">
                    Undo (keep unstaged)
                  </button>
                </div>
              )}
              {openId === commit.id && (
                <ul className="commit-files">
                  {error && <li role="alert" className="error">{error}</li>}
                  {files.map((file) => (
                    <li key={file.path}>
                      <button className={`change-name ${selected?.commit === commit.id && selected.path === file.path ? "change-selected" : ""}`} onClick={() => onSelect(commit.id, file.path)}>
                        <span className="kind">{file.status}</span>
                        <span className="change-path">{`\u200e${file.path}`}</span>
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
