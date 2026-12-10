import { useEffect, useState } from "react";

interface Health {
  name: string;
  version: string;
}

type DaemonState =
  | { status: "connecting" }
  | { status: "offline" }
  | { status: "locked"; health: Health }
  | { status: "ready"; health: Health };

async function readDaemon(signal: AbortSignal): Promise<DaemonState> {
  const healthResponse = await fetch("/health", { signal });
  if (!healthResponse.ok) return { status: "offline" };
  const health = (await healthResponse.json()) as Health;
  const session = await fetch("/api/session", { signal });
  return { status: session.ok ? "ready" : "locked", health };
}

export function App() {
  const [daemon, setDaemon] = useState<DaemonState>({ status: "connecting" });

  useEffect(() => {
    const controller = new AbortController();
    readDaemon(controller.signal)
      .then(setDaemon)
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
        {daemon.status === "offline" && "The daemon is not reachable."}
        {daemon.status === "locked" && (
          <>
            Daemon {daemon.health.version} is running, but this browser is not signed in. Run <code>helm-core url</code> and open the link it prints.
          </>
        )}
        {daemon.status === "ready" && `Daemon ${daemon.health.version} is running.`}
      </p>
    </main>
  );
}
