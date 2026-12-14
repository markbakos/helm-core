import { useEffect, useState } from "react";
import { api, errorMessage } from "../../shared/api/client";
import type { AgentHarness, Candidate, Overview, Session } from "../../shared/api/types";
import { ScriptsPanel } from "../scripts/ScriptsPanel";
import { FolderPicker } from "../../shared/ui/FolderPicker";

const HARNESS_LABEL: Record<AgentHarness, string> = { claude: "Claude Code", codex: "Codex" };

interface Props {
  overview: Overview;
  onChange: () => void;
  onShowSessions: (sessions: Session[]) => void;
}

export function SetupPanel({ overview, onChange, onShowSessions }: Props) {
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
      <ProfilesSection overview={overview} run={run} />
      <ProjectsSection overview={overview} run={run} onChange={onChange} onShowSessions={onShowSessions} />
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

function ProfilesSection({ overview, run }: SectionProps) {
  const [dir, setDir] = useState("");
  const [harness, setHarness] = useState<AgentHarness | "">("");
  const [candidates, setCandidates] = useState<Candidate[]>([]);
  const [isBrowsing, setIsBrowsing] = useState(false);

  useEffect(() => {
    let isCurrent = true;
    api<Candidate[]>("/discover")
      .then((found) => isCurrent && setCandidates(found))
      .catch(() => isCurrent && setCandidates([]));
    return () => {
      isCurrent = false;
    };
  }, [overview.profiles.length]);

  return (
    <section aria-labelledby="profiles-heading">
      <h2 id="profiles-heading">Profiles</h2>
      <p className="muted">A profile is a tool’s settings folder, for example a separate Codex or Claude Code account.</p>
      {candidates.length > 0 && (
        <div className="found">
          <h3>Found on this computer</h3>
          <ul>
            {candidates.map((candidate) => (
              <li key={`${candidate.harness}:${candidate.dir}`}>
                <span>
                  {candidate.name} <span className="muted">· {HARNESS_LABEL[candidate.harness]} · {candidate.dir}</span>
                </span>
                <button onClick={() => void run(() => api("/profiles", { method: "POST", body: { dir: candidate.dir, harness: candidate.harness } }))}>Add</button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <ul className="items">
        {overview.profiles.map((profile) => (
          <li key={profile.id}>
            <span>
              {profile.name} <span className="muted">· {HARNESS_LABEL[profile.harness]} · {profile.dir}</span>
            </span>
            <button onClick={() => void run(() => api(`/profiles/${profile.id}`, { method: "DELETE" }))}>Remove</button>
          </li>
        ))}
      </ul>
      <form
        className="inline-form"
        onSubmit={(event) => {
          event.preventDefault();
          void run(async () => {
            await api("/profiles", { method: "POST", body: { dir, harness: harness || undefined } });
            setDir("");
          });
        }}
      >
        <label>
          Folder
          <span className="field-row">
            <input value={dir} onChange={(event) => setDir(event.target.value)} placeholder="~/.codex-work" required />
            <button type="button" onClick={() => setIsBrowsing(true)}>
              Browse…
            </button>
          </span>
        </label>
        <label>
          Tool
          <select value={harness} onChange={(event) => setHarness(event.target.value as AgentHarness | "")}>
            <option value="">Detect</option>
            <option value="claude">Claude Code</option>
            <option value="codex">Codex</option>
          </select>
        </label>
        <button type="submit">Add profile</button>
      </form>
      <FolderPicker
        isOpen={isBrowsing}
        title="Choose a profile folder"
        startPath={dir}
        onSelect={(path) => {
          setDir(path);
          setIsBrowsing(false);
        }}
        onClose={() => setIsBrowsing(false)}
      />
    </section>
  );
}

function ProjectsSection({ overview, run, onChange, onShowSessions }: SectionProps & Pick<Props, "onChange" | "onShowSessions">) {
  const [path, setPath] = useState("");
  const [profile, setProfile] = useState("");
  const [isBrowsing, setIsBrowsing] = useState(false);

  return (
    <section aria-labelledby="projects-heading">
      <h2 id="projects-heading">Projects</h2>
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
            <ScriptsPanel project={project} sessions={overview.sessions} onShow={onShowSessions} onChanged={onChange} />
          </li>
        ))}
      </ul>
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
      <FolderPicker
        isOpen={isBrowsing}
        title="Choose a project folder"
        startPath={path}
        onSelect={(selected) => {
          setPath(selected);
          setIsBrowsing(false);
        }}
        onClose={() => setIsBrowsing(false)}
      />
    </section>
  );
}
