import { useCallback, useEffect, useState } from "react";
import { isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { errorMessage } from "../../shared/api/client";
import type { Profile } from "../../shared/api/types";
import { addMcpServer, fetchMcpServers, removeMcpServer, type McpServer } from "./agentsApi";

/** The MCP servers a profile has set up: list, add (a local command or a web address) and remove. */
export function McpPanel({ profile }: { profile: Profile }) {
  const [servers, setServers] = useState<McpServer[] | null>(null);
  const [kind, setKind] = usePersistentState<"stdio" | "http">("helm-core.mcp-kind", "stdio", (v): v is "stdio" | "http" => v === "stdio" || v === "http");
  const [name, setName] = usePersistentState(`helm-core.mcp-name.${profile.id}`, "", isString);
  const [target, setTarget] = usePersistentState(`helm-core.mcp-target.${profile.id}`, "", isString);
  const [env, setEnv] = usePersistentState(`helm-core.mcp-env.${profile.id}`, "", isString);
  const [isBusy, setIsBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(
    async (signal?: AbortSignal) => {
      try {
        setServers(await fetchMcpServers(profile.id, signal));
      } catch (failure) {
        if (!signal?.aborted) setError(errorMessage(failure));
      }
    },
    [profile.id],
  );

  useEffect(() => {
    const controller = new AbortController();
    setServers(null);
    setError(null);
    void load(controller.signal);
    return () => controller.abort();
  }, [load]);

  const run = async (action: () => Promise<unknown>) => {
    setIsBusy(true);
    setError(null);
    try {
      await action();
      await load();
      return true;
    } catch (failure) {
      setError(errorMessage(failure));
      return false;
    } finally {
      setIsBusy(false);
    }
  };

  const handleAdd = async () => {
    const entries = env.split("\n").map((line) => line.trim()).filter(Boolean);
    const added = await run(() => addMcpServer(profile.id, kind === "http" ? { name: name.trim(), url: target.trim(), env: [] } : { name: name.trim(), command: target.trim(), env: entries }));
    if (added) {
      setName("");
      setTarget("");
      setEnv("");
    }
  };

  return (
    <section className="mcp" aria-label="MCP servers">
      <p className="muted">Servers set up for this profile only. Changes are made by the tool itself and apply to sessions started afterwards.</p>
      {servers === null && !error && <p className="muted">Loading…</p>}
      {servers?.length === 0 && <p className="muted">No MCP servers yet.</p>}
      <ul className="mcp-list">
        {servers?.map((server) => (
          <li key={server.name}>
            <span>
              <strong>{server.name}</strong> <span className="tag">{server.kind === "http" ? "web" : "local"}</span>
              <br />
              <code className="muted">{server.detail}</code>
            </span>
            <button
              disabled={isBusy}
              onClick={() => {
                if (window.confirm(`Remove the MCP server “${server.name}” from ${profile.name}?`)) void run(() => removeMcpServer(profile.id, server.name));
              }}
            >
              Remove
            </button>
          </li>
        ))}
      </ul>
      <form
        className="mcp-form"
        onSubmit={(event) => {
          event.preventDefault();
          void handleAdd();
        }}
      >
        <h3>Add a server</h3>
        <div role="radiogroup" aria-label="Kind of server" className="choice-row">
          <label className="choice">
            <input type="radio" name="mcp-kind" checked={kind === "stdio"} onChange={() => setKind("stdio")} /> Local command
          </label>
          <label className="choice">
            <input type="radio" name="mcp-kind" checked={kind === "http"} onChange={() => setKind("http")} /> Web address
          </label>
        </div>
        <label>
          Name
          <input type="text" value={name} onChange={(event) => setName(event.target.value)} placeholder="filesystem" required />
        </label>
        <label>
          {kind === "http" ? "Address" : "Command"}
          <input type="text" value={target} onChange={(event) => setTarget(event.target.value)} placeholder={kind === "http" ? "https://example.com/mcp" : "npx -y @modelcontextprotocol/server-filesystem /home/me"} spellCheck={false} required />
        </label>
        {kind === "stdio" && (
          <label>
            Environment (one KEY=value per line, optional)
            <textarea value={env} onChange={(event) => setEnv(event.target.value)} rows={2} spellCheck={false} />
          </label>
        )}
        <button type="submit" className="primary" disabled={isBusy || name.trim() === "" || target.trim() === ""}>
          Add server
        </button>
      </form>
      {error && <p role="alert" className="error">{error}</p>}
    </section>
  );
}
