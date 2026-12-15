import { useEffect, useRef, useState } from "react";
import { isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { errorMessage } from "../../shared/api/client";
import type { Mode, Overview, Session } from "../../shared/api/types";
import { startSession } from "./actions";

const MODES: { value: Mode; label: string; hint: string }[] = [
  { value: "continue", label: "Continue last", hint: "Pick up the most recent conversation in this folder" },
  { value: "pick", label: "Choose a previous one", hint: "Open the tool’s own session list" },
  { value: "new", label: "Start fresh", hint: "A new conversation" },
];

interface Props {
  isOpen: boolean;
  overview: Overview;
  onClose: () => void;
  onStarted: (session: Session) => void;
}

export function NewSessionDialog({ isOpen, overview, onClose, onStarted }: Props) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [projectId, setProjectId] = usePersistentState("helm-core.new-session-project", "", isString);
  const [profileChoice, setProfileChoice] = usePersistentState("helm-core.new-session-profile", "", isString);
  const [mode, setMode] = usePersistentState<Mode>("helm-core.new-session-mode", "continue", (v): v is Mode => v === "new" || v === "continue" || v === "pick" || v === "resume");
  const [error, setError] = useState<string | null>(null);
  const [isStarting, setIsStarting] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (isOpen && !dialog.open) dialog.showModal();
    if (!isOpen && dialog.open) dialog.close();
  }, [isOpen]);

  const project = overview.projects.find((p) => p.id === projectId) ?? overview.projects[0];
  const profileId = profileChoice || project?.profile || overview.profiles[0]?.id || "";

  async function handleSubmit(event: React.FormEvent) {
    event.preventDefault();
    if (!project) return;
    setIsStarting(true);
    setError(null);
    try {
      onStarted(await startSession(project.id, profileId, mode));
      onClose();
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setIsStarting(false);
    }
  }

  const isReady = overview.projects.length > 0 && overview.profiles.length > 0;

  return (
    <dialog ref={dialogRef} className="dialog" onClose={onClose} aria-labelledby="new-session-title">
      <form onSubmit={(event) => void handleSubmit(event)}>
        <h2 id="new-session-title">New session</h2>
        {!isReady ? (
          <p>Add at least one profile and one project in Setup first.</p>
        ) : (
          <>
            <label>
              Project
              <select value={project?.id ?? ""} onChange={(event) => { setProjectId(event.target.value); setProfileChoice(""); }}>
                {overview.projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Profile
              <select value={profileId} onChange={(event) => setProfileChoice(event.target.value)}>
                {overview.profiles.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} · {p.harness === "claude" ? "Claude Code" : "Codex"}
                  </option>
                ))}
              </select>
            </label>
            <fieldset>
              <legend>Conversation</legend>
              {MODES.map((option) => (
                <label key={option.value} className="choice">
                  <input type="radio" name="mode" value={option.value} checked={mode === option.value} onChange={() => setMode(option.value)} />
                  <span>
                    {option.label}
                    <span className="muted"> — {option.hint}</span>
                  </span>
                </label>
              ))}
            </fieldset>
          </>
        )}
        {error && (
          <p role="alert" className="error">
            {error}
          </p>
        )}
        <div className="dialog-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={!isReady || isStarting}>
            {isStarting ? "Starting…" : "Start"}
          </button>
        </div>
      </form>
    </dialog>
  );
}
