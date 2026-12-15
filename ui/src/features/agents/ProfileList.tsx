import { useEffect, useState } from "react";
import { isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { api, errorMessage } from "../../shared/api/client";
import type { AgentHarness, Candidate, Profile } from "../../shared/api/types";
import { FolderPicker } from "../../shared/ui/FolderPicker";
import { addProfile, createProfile } from "./agentsApi";

export const HARNESS_LABEL: Record<AgentHarness, string> = { claude: "Claude Code", codex: "Codex" };

interface Props {
  profiles: Profile[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onChanged: () => void;
}

/** Every profile, the ones found on this computer to add, and a form for making a new one. */
export function ProfileList({ profiles, selectedId, onSelect, onChanged }: Props) {
  const [candidates, setCandidates] = useState<Candidate[]>([]);
  const [harness, setHarness] = usePersistentState<AgentHarness>("helm-core.new-profile-harness", "codex", (v): v is AgentHarness => v === "codex" || v === "claude");
  const [name, setName] = usePersistentState("helm-core.new-profile-name", "", isString);
  const [dir, setDir] = usePersistentState("helm-core.new-profile-dir", "", isString);
  const [isBrowsing, setIsBrowsing] = useState(false);
  const [isBusy, setIsBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let isCurrent = true;
    api<Candidate[]>("/discover")
      .then((found) => isCurrent && setCandidates(found))
      .catch(() => isCurrent && setCandidates([]));
    return () => {
      isCurrent = false;
    };
  }, [profiles.length]);

  const run = async (action: () => Promise<Profile>) => {
    setIsBusy(true);
    setError(null);
    try {
      const profile = await action();
      onChanged();
      onSelect(profile.id);
      return true;
    } catch (failure) {
      setError(errorMessage(failure));
      return false;
    } finally {
      setIsBusy(false);
    }
  };

  const slug = name.trim().toLowerCase().replace(/[^\p{L}\p{N}_]+/gu, "-").replace(/^-+|-+$/g, "");
  const defaultDir = `~/.${harness === "claude" ? "claude" : "codex"}-profiles/${slug || "name"}`;

  return (
    <nav className="git-projects" aria-label="Profiles">
      <ul>
        {profiles.map((profile) => (
          <li key={profile.id}>
            <button className="git-project" aria-current={profile.id === selectedId ? "true" : undefined} onClick={() => onSelect(profile.id)}>
              <span className="git-summary">
                <span className="git-summary-name">{profile.name}</span>
                <span className="muted git-summary-detail">{HARNESS_LABEL[profile.harness]}</span>
              </span>
            </button>
          </li>
        ))}
      </ul>
      {candidates.length > 0 && (
        <div className="profile-found">
          <h3>Found on this computer</h3>
          <ul>
            {candidates.map((candidate) => (
              <li key={`${candidate.harness}:${candidate.dir}`}>
                <span>
                  {candidate.name} <span className="muted">· {HARNESS_LABEL[candidate.harness]}</span>
                </span>
                <button disabled={isBusy} onClick={() => void run(() => addProfile(candidate.dir, candidate.harness))} title={candidate.dir}>
                  Add
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <form
        className="profile-new"
        onSubmit={(event) => {
          event.preventDefault();
          void run(() => createProfile(name, harness, dir.trim())).then((ok) => {
            if (ok) {
              setName("");
              setDir("");
            }
          });
        }}
      >
        <h3>New profile</h3>
        <p className="muted">For a new account: this makes its folder, then use Sign in to log in to it.</p>
        <label>
          Tool
          <select value={harness} onChange={(event) => setHarness(event.target.value as AgentHarness)}>
            <option value="codex">Codex</option>
            <option value="claude">Claude Code</option>
          </select>
        </label>
        <label>
          Name
          <input type="text" value={name} onChange={(event) => setName(event.target.value)} placeholder="work" required />
        </label>
        <label>
          Folder
          <span className="field-row">
            <input type="text" value={dir} onChange={(event) => setDir(event.target.value)} placeholder={defaultDir} />
            <button type="button" onClick={() => setIsBrowsing(true)}>
              Browse…
            </button>
          </span>
        </label>
        <button type="submit" className="primary" disabled={isBusy || name.trim() === ""}>
          Create profile
        </button>
      </form>
      {error && <p role="alert" className="error">{error}</p>}
      <FolderPicker
        isOpen={isBrowsing}
        title="Choose the profile folder"
        startPath={dir}
        onSelect={(path) => {
          setDir(path);
          setIsBrowsing(false);
        }}
        onClose={() => setIsBrowsing(false)}
      />
    </nav>
  );
}
