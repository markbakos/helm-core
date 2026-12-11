import { useCallback, useEffect, useState } from "react";
import { ApiError, api } from "../../shared/api/client";
import type { Overview } from "../../shared/api/types";

export type Connection = "loading" | "online" | "locked" | "offline";

const POLL_MS = 1500;

/** Keeps the daemon's overview fresh. The last good data stays on screen if the daemon blips. */
export function useOverview() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [connection, setConnection] = useState<Connection>("loading");

  const refresh = useCallback(async (signal?: AbortSignal) => {
    try {
      const next = await api<Overview>("/overview", { signal });
      setOverview(next);
      setConnection("online");
    } catch (error) {
      if (signal?.aborted) return;
      setConnection(error instanceof ApiError && error.status === 401 ? "locked" : "offline");
    }
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    let timer: number | undefined;
    const poll = async () => {
      await refresh(controller.signal);
      if (!controller.signal.aborted) timer = window.setTimeout(() => void poll(), POLL_MS);
    };
    void poll();
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [refresh]);

  return { overview, connection, refresh: () => refresh() };
}
