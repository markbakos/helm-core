import { useEffect, useState } from "react";
import { errorMessage } from "../../shared/api/client";
import type { GitDiff } from "../../shared/api/types";
import { fetchDiff } from "./gitApi";

export interface DiffTarget {
  path: string;
  /** Set to show what an earlier commit did to the file. */
  commit?: string;
}

function lineClass(line: string): string {
  if (line.startsWith("+++") || line.startsWith("---") || line.startsWith("diff ") || line.startsWith("index ")) return "diff-meta";
  if (line.startsWith("@@")) return "diff-hunk";
  if (line.startsWith("+")) return "diff-add";
  if (line.startsWith("-")) return "diff-del";
  return "";
}

interface Props {
  projectId: string;
  target: DiffTarget | null;
  /** Changes whenever the files may have changed, so the open diff reloads. */
  refreshKey: string;
}

export function DiffView({ projectId, target, refreshKey }: Props) {
  const [diff, setDiff] = useState<GitDiff | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!target) {
      setDiff(null);
      return;
    }
    const controller = new AbortController();
    fetchDiff(projectId, target.path, target.commit, controller.signal)
      .then((next) => {
        setDiff(next);
        setError(null);
      })
      .catch((failure: unknown) => {
        if (controller.signal.aborted) return;
        setDiff(null);
        setError(errorMessage(failure));
      });
    return () => controller.abort();
  }, [projectId, target?.path, target?.commit, refreshKey]);

  if (!target) return <p className="muted diff-empty">Select a file to see its changes.</p>;
  if (error) return <p role="alert" className="error">{error}</p>;
  if (!diff) return <p className="muted diff-empty">Loading…</p>;
  if (diff.text.trim() === "") return <p className="muted diff-empty">No textual changes to show.</p>;
  return (
    <div className="diff" aria-label={`Changes to ${target.path}`}>
      <p className="diff-path">{target.path}</p>
      <pre>
        {diff.text.split("\n").map((line, index) => (
          <span key={index} className={`diff-line ${lineClass(line)}`}>
            {line || " "}
            {"\n"}
          </span>
        ))}
      </pre>
      {diff.truncated && <p className="muted">The diff is long; only the start is shown.</p>}
    </div>
  );
}
