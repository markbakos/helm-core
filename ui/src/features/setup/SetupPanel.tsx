import { useState } from "react";
import { isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { api, errorMessage } from "../../shared/api/client";
import type { Overview } from "../../shared/api/types";
import { FolderPicker } from "../../shared/ui/FolderPicker";

interface Props {
  overview: Overview;
  onChange: () => void;
}

export function SetupPanel({ overview, onChange }: Props) {
  const [error, setError] = useState<string | null>(null);

  /** Runs a change, shows the daemon's reason if it refuses, and refreshes the overview. */
  async function run(action: () => Promise<unknown>) {
    setError(null);
    try {
      await action();
      onChange();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }

  return (
    <div className="setup">
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <NotificationsSection overview={overview} run={run} />
      <ProjectsSection overview={overview} run={run} />
    </div>
  );
}

interface SectionProps {
  overview: Overview;
  run: (action: () => Promise<unknown>) => Promise<void>;
}

function NotificationsSection({ overview, run }: SectionProps) {
  return (
    <section aria-labelledby="notifications-heading">
      <h2 id="notifications-heading">Notifications</h2>
      <label className="choice">
        <input type="checkbox" checked={overview.settings.notifications} onChange={(event) => void run(() => api("/settings", { method: "PATCH", body: { notifications: event.target.checked } }))} />
        <span>
          Desktop notification when a session needs you or finishes
          <span className="muted"> — mute single projects below</span>
        </span>
      </label>
    </section>
  );
}

function ProjectsSection({ overview, run }: SectionProps) {
  const [path, setPath] = usePersistentState("helm-core.setup-path", "", isString);
  const [profile, setProfile] = usePersistentState("helm-core.setup-profile", "", isString);
  const [isBrowsing, setIsBrowsing] = useState(false);

  return (
    <section aria-labelledby="projects-heading">
      <h2 id="projects-heading">Projects</h2>
      <form
        className="inline-form"
        onSubmit={(event) => {
          event.preventDefault();
          void run(async () => {
            await api("/projects", { method: "POST", body: { path, profile: profile || undefined } });
            setPath("");
          });
        }}
      >
        <label>
          Folder
          <span className="field-row">
            <input value={path} onChange={(event) => setPath(event.target.value)} placeholder="~/projects/my-app" required />
            <button type="button" onClick={() => setIsBrowsing(true)}>
              Browse…
            </button>
          </span>
        </label>
        <label>
          Default profile
          <select value={profile} onChange={(event) => setProfile(event.target.value)}>
            <option value="">None</option>
            {overview.profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <button type="submit">Add project</button>
      </form>
      <ul className="items">
        {overview.projects.map((project) => (
          <li key={project.id}>
            <span>
              {project.name} <span className="muted">· {project.path}</span>
            </span>
            <span className="row-controls">
              <select
                aria-label={`Default profile for ${project.name}`}
                value={project.profile ?? ""}
                onChange={(event) => void run(() => api(`/projects/${project.id}`, { method: "PATCH", body: { profile: event.target.value || null } }))}
              >
                <option value="">No default profile</option>
                {overview.profiles.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
              <label className="choice">
                <input type="checkbox" checked={project.muted} onChange={(event) => void run(() => api(`/projects/${project.id}`, { method: "PATCH", body: { muted: event.target.checked } }))} />
                Mute
              </label>
              <button onClick={() => void run(() => api(`/projects/${project.id}`, { method: "DELETE" }))}>Remove</button>
            </span>
          </li>
        ))}
      </ul>
      <FolderPicker
        isOpen={isBrowsing}
        title="Choose a project folder"
        startPath={path}
        places={[...new Set(overview.projects.map((p) => p.path.replace(/\/[^/]*$/, "") || "/"))]}
        onSelect={(selected) => {
          setPath(selected);
          setIsBrowsing(false);
        }}
        onClose={() => setIsBrowsing(false)}
      />
    </section>
  );
}
