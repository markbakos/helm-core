import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../../shared/api/client";
import type { GitStatus } from "../../shared/api/types";
import { fetchStatus } from "./gitApi";

/** A project's git status, refreshed on an interval while the page is visible, and on demand. */
export function useGitStatus(projectId: string, intervalMs: number) {
  const [status, setStatus] = useState<GitStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [version, setVersion] = useState(0);

  useEffect(() => {
    setStatus(null);
    setError(null);
  }, [projectId]);

  useEffect(() => {
    const controller = new AbortController();
    let timer: number | undefined;
    const load = async () => {
      if (!document.hidden) {
        try {
          setStatus(await fetchStatus(projectId, controller.signal));
          setError(null);
        } catch (failure) {
          if (controller.signal.aborted) return;
          setError(errorMessage(failure));
        }
      }
      if (!controller.signal.aborted) timer = window.setTimeout(() => void load(), intervalMs);
    };
    void load();
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [projectId, intervalMs, version]);

  const reload = useCallback(() => setVersion((value) => value + 1), []);
  return { status, error, reload };
}
