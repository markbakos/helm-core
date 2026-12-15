import { useState } from "react";
import { errorMessage } from "../../shared/api/client";
import type { ChangeKind, GitChange, GitStatus } from "../../shared/api/types";
import { isBoolean, isBooleanRecord, isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { commitFiles, discardChange, ignorePath } from "./gitApi";

const KIND_LABEL: Record<ChangeKind, string> = {
  added: "A",
  modified: "M",
  deleted: "D",
  renamed: "R",
  untracked: "?",
  conflicted: "!",
};

interface Props {
  projectId: string;
  status: GitStatus;
  selectedPath: string | null;
  onSelect: (path: string) => void;
  onChanged: () => void;
}

/** The commit window: every changed file with a checkbox, a message, and Commit / Commit and Push. */
export function ChangesPanel({ projectId, status, selectedPath, onSelect, onChanged }: Props) {
  const [toggled, setToggled] = usePersistentState<Record<string, boolean>>(`helm-core.changes-toggled.${projectId}`, {}, isBooleanRecord);
  const [message, setMessage] = usePersistentState(`helm-core.commit-message.${projectId}`, "", isString);
  const [isAmending, setIsAmending] = usePersistentState(`helm-core.amend.${projectId}`, false, isBoolean);
  const [isBusy, setIsBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [ignoring, setIgnoring] = useState<string | null>(null);

  // New files start unticked, like JetBrains' unversioned files; the rest start ticked. Derived, not stored.
  const isChecked = (change: GitChange) => toggled[change.path] ?? change.kind !== "untracked";
  const checkedPaths = status.changes.filter((change) => isChecked(change) && change.kind !== "conflicted").map((change) => change.path);
  const hasMessage = message.trim() !== "";
  const canCommit = !isBusy && (isAmending ? hasMessage || checkedPaths.length > 0 : hasMessage && checkedPaths.length > 0);

  const setAll = (value: boolean) => setToggled(Object.fromEntries(status.changes.map((change) => [change.path, value])));

  const commit = async (push: boolean) => {
    setIsBusy(true);
    setError(null);
    setNotice(null);
    try {
      const result = await commitFiles(projectId, message, checkedPaths, { amend: isAmending, push });
      setMessage("");
      setToggled({});
      setIsAmending(false);
      setNotice(result.push_error ? null : push ? "Committed and pushed." : "Committed.");
      if (result.push_error) setError(`Committed, but the push failed: ${result.push_error}`);
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setIsBusy(false);
    }
  };

  const ignore = async (change: GitChange, scope: "file" | "folder") => {
    setIgnoring(null);
    setError(null);
    try {
      const { pattern } = await ignorePath(projectId, change.path, scope);
      setNotice(`Added ${pattern} to .gitignore.`);
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const discard = async (change: GitChange) => {
    const what = change.kind === "untracked" ? "Delete this new file" : "Discard your changes to this file";
    if (!window.confirm(`${what}?\n\n${change.path}\n\nA patch of what is lost is saved in Helm Core's backups folder first.`)) return;
    setError(null);
    try {
      await discardChange(projectId, change.path);
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  return (
    <section aria-labelledby="changes-heading" className="git-panel">
      <div className="git-panel-head">
        <h3 id="changes-heading">Changes ({status.changes.length})</h3>
        {status.changes.length > 0 && (
          <span className="git-panel-actions">
            <button className="link-button" onClick={() => setAll(true)}>
              All
            </button>
            <button className="link-button" onClick={() => setAll(false)}>
              None
            </button>
          </span>
        )}
      </div>
      {status.changes.length === 0 ? (
        <p className="muted">Nothing to commit.</p>
      ) : (
        <ul className="change-list">
          {status.changes.map((change) => (
            <li key={change.path} className={change.path === selectedPath ? "change-selected" : ""}>
              <input
                type="checkbox"
                checked={isChecked(change)}
                disabled={change.kind === "conflicted"}
                onChange={(event) => setToggled((current) => ({ ...current, [change.path]: event.target.checked }))}
                aria-label={`Include ${change.path} in the commit`}
              />
              <button className="change-name" onClick={() => onSelect(change.path)} title={change.from ? `${change.from} → ${change.path}` : change.path}>
                <span className={`kind kind-${change.kind}`} title={change.kind}>
                  {KIND_LABEL[change.kind]}
                </span>
                <span className="change-path">{`\u200e${change.path}`}</span>
              </button>
              {change.kind === "untracked" && (
                <button className="icon-button" onClick={() => setIgnoring((current) => (current === change.path ? null : change.path))} aria-expanded={ignoring === change.path} aria-label={`Add ${change.path} to .gitignore`} title="Add to .gitignore">
                  ⊘
                </button>
              )}
              <button className="icon-button" onClick={() => void discard(change)} aria-label={`Discard changes to ${change.path}`} title="Discard changes">
                ↺
              </button>
              {ignoring === change.path && (
                <span className="ignore-choice">
                  Add to .gitignore:
                  <button className="link-button" onClick={() => void ignore(change, "file")}>
                    this file
                  </button>
                  {change.path.includes("/") && (
                    <button className="link-button" onClick={() => void ignore(change, "folder")}>
                      its folder ({change.path.slice(0, change.path.lastIndexOf("/"))}/)
                    </button>
                  )}
                </span>
              )}
            </li>
          ))}
        </ul>
      )}
      <label className="visually-hidden" htmlFor="commit-message">
        Commit message
      </label>
      <textarea id="commit-message" className="commit-message" value={message} onChange={(event) => setMessage(event.target.value)} placeholder="Commit message" rows={3} />
      <label className="choice">
        <input type="checkbox" checked={isAmending} onChange={(event) => setIsAmending(event.target.checked)} />
        Amend the previous commit
      </label>
      {isAmending && <p className="muted">Amending rewrites the last commit. Do not amend one you already pushed.</p>}
      <div className="commit-actions">
        <button className="primary" disabled={!canCommit} onClick={() => void commit(false)}>
          {isAmending ? "Amend" : `Commit ${checkedPaths.length > 0 ? `(${checkedPaths.length})` : ""}`}
        </button>
        <button disabled={!canCommit} onClick={() => void commit(true)}>
          {isAmending ? "Amend and Push" : "Commit and Push"}
        </button>
      </div>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {notice && <p role="status" className="hint">{notice}</p>}
    </section>
  );
}
