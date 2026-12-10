import { useEffect, useState } from "react";

interface Health {
  name: string;
  version: string;
}

type DaemonState = { status: "connecting" } | { status: "online"; health: Health } | { status: "offline" };

export function App() {
  const [daemon, setDaemon] = useState<DaemonState>({ status: "connecting" });

  useEffect(() => {
    const controller = new AbortController();
    fetch("/health", { signal: controller.signal })
      .then((response) => (response.ok ? (response.json() as Promise<Health>) : Promise.reject(new Error(String(response.status)))))
      .then((health) => setDaemon({ status: "online", health }))
      .catch((error: unknown) => {
        if (!(error instanceof DOMException && error.name === "AbortError")) setDaemon({ status: "offline" });
      });
    return () => controller.abort();
  }, []);

  return (
    <main>
      <h1>Helm Core</h1>
      <p role="status">
        {daemon.status === "connecting" && "Connecting to the daemon…"}
        {daemon.status === "online" && `Daemon ${daemon.health.version} is running.`}
        {daemon.status === "offline" && "The daemon is not reachable."}
      </p>
    </main>
  );
}
