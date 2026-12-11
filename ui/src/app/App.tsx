import { useOverview } from "../features/overview/useOverview";
import { Workspace } from "./Workspace";

export function App() {
  const { overview, connection, refresh } = useOverview();

  if (connection === "locked") {
    return (
      <main className="gate">
        <h1>Helm Core</h1>
        <p role="status">
          This browser is not signed in. Run <code>helm-core url</code> and open the link it prints.
        </p>
      </main>
    );
  }
  if (!overview) {
    return (
      <main className="gate">
        <h1>Helm Core</h1>
        <p role="status">{connection === "offline" ? "The daemon is not reachable." : "Connecting to the daemon…"}</p>
      </main>
    );
  }
  return <Workspace overview={overview} isOffline={connection === "offline"} onChange={() => void refresh()} />;
}
