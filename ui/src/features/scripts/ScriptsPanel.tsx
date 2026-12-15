import { useState } from "react";
import { forgetPersisted, isNullableString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { errorMessage } from "../../shared/api/client";
import type { Project, Script, Session } from "../../shared/api/types";
import { ScriptEditor } from "./ScriptEditor";
import { saveScripts, startScript, stopScript } from "./scriptsApi";

interface Props {
  project: Project;
  sessions: Session[];
  onShow: (sessions: Session[]) => void;
  /** Called after anything changed on the daemon, so the overview is fetched again. */
  onChanged: () => void;
}

const NEW_SCRIPT: Script = { id: "", name: "", steps: [] };

/** The project's commands: start them together, stop them, and edit what they run. */
export function ScriptsPanel({ project, sessions, onShow, onChanged }: Props) {
  const scripts = project.scripts ?? [];
  const [wanted, setEditing] = usePersistentState<string | null>(`helm-core.script-editing.${project.id}`, null, isNullableString); // a script id, or "new"
  const editing = wanted === "new" || scripts.some((s) => s.id === wanted) ? wanted : null;
  const draftKey = (id: string | null) => `helm-core.script-draft.${project.id}.${id || "new"}`;
  const closeEditor = () => {
    forgetPersisted(`${draftKey(editing)}.name`);
    forgetPersisted(`${draftKey(editing)}.steps`);
    setEditing(null);
  };
  const [error, setError] = useState<string | null>(null);

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const persist = (next: Script[]) =>
    run(async () => {
      await saveScripts(project.id, next);
      closeEditor();
    });

  return (
    <section className="scripts" aria-label="Commands">
      <header className="scripts-head">
        <h3>Commands</h3>
        <button onClick={() => setEditing("new")} disabled={editing !== null}>
          Add commands
        </button>
      </header>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {scripts.length === 0 && editing !== "new" && <p className="muted">Save any command for this project (<code>npm run start:dev</code>, an update script, a deploy) and run it from here with one click.</p>}
      <ul className="script-list">
        {scripts.map((script) => {
          if (editing === script.id) {
            return (
              <li key={script.id}>
                <ScriptEditor
                  draftKey={draftKey(script.id)}
                  initial={script}
                  onCancel={closeEditor}
                  onSave={(saved) => void persist(scripts.map((s) => (s.id === script.id ? saved : s)))}
                  onDelete={() => {
                    if (window.confirm(`Delete “${script.name}”?`)) void persist(scripts.filter((s) => s.id !== script.id));
                  }}
                />
              </li>
            );
          }
          const runs = sessions.filter((s) => s.project_id === project.id && s.script?.id === script.id).sort((a, b) => (a.script?.step ?? 0) - (b.script?.step ?? 0));
          const live = runs.filter((s) => s.state !== "stopped");
          const failed = live.length === 0 ? runs.find((s) => s.exit_code) : undefined;
          return (
            <li key={script.id} className="script">
              <div className="script-main">
                <strong>{script.name}</strong>
                <span className={`script-state ${live.length > 0 ? "script-running" : ""}`}>
                  {live.length > 0 ? `Running ${live.length}/${script.steps.length}` : failed ? `Exited (code ${failed.exit_code})` : runs.length > 0 ? "Stopped" : "Not running"}
                </span>
                <span className="script-actions">
                  <button className="primary" disabled={live.length > 0} onClick={() => void run(() => startScript(project.id, script.id))}>
                    Start
                  </button>
                  <button onClick={() => void run(() => stopScript(project.id, script.id))} title={script.steps.some((s) => s.stop) ? "Runs the stop commands" : "Sends Ctrl+C to what is running"}>
                    Stop
                  </button>
                  <button onClick={() => onShow(runs)} disabled={runs.length === 0}>
                    Output
                  </button>
                  <button onClick={() => setEditing(script.id)} disabled={editing !== null || live.length > 0} title={live.length > 0 ? "Stop it before editing" : undefined}>
                    Edit
                  </button>
                </span>
              </div>
              <ol className="script-commands muted">
                {script.steps.map((step, index) => (
                  <li key={index}>
                    <code>{step.command}</code>
                    {step.stop ? <> · stop: <code>{step.stop}</code></> : null}
                  </li>
                ))}
              </ol>
            </li>
          );
        })}
        {editing === "new" && (
          <li>
            <ScriptEditor draftKey={draftKey("new")} initial={NEW_SCRIPT} onCancel={closeEditor} onSave={(saved) => void persist([...scripts, saved])} />
          </li>
        )}
      </ul>
    </section>
  );
}
