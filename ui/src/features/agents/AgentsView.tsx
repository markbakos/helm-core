import { useState } from "react";
import { isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { errorMessage } from "../../shared/api/client";
import type { Profile, Session } from "../../shared/api/types";
import { openProfileFolder, profileTerminal, removeProfile } from "./agentsApi";
import { InstructionsPanel } from "./InstructionsPanel";
import { McpPanel } from "./McpPanel";
import { HARNESS_LABEL, ProfileList } from "./ProfileList";

interface Props {
  profiles: Profile[];
  onOpenSession: (session: Session) => void;
  onChanged: () => void;
}

type Tab = "instructions" | "mcp";

/** The Agents tab: every profile, with its instructions file, MCP servers, folder and terminal. */
export function AgentsView({ profiles, onOpenSession, onChanged }: Props) {
  const [profileId, setProfileId] = usePersistentState<string>("helm-core.profile", profiles[0]?.id ?? "", isString);
  const [tab, setTab] = usePersistentState<Tab>("helm-core.agent-tab", "instructions", (v): v is Tab => v === "instructions" || v === "mcp");
  const [error, setError] = useState<string | null>(null);
  const profile = profiles.find((p) => p.id === profileId) ?? profiles[0] ?? null;

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const instructionsName = profile?.harness === "claude" ? "CLAUDE.md" : "AGENTS.md";

  return (
    <div className="git-view">
      <ProfileList profiles={profiles} selectedId={profile?.id ?? null} onSelect={setProfileId} onChanged={onChanged} />
      {profile ? (
        <div className="project-detail">
          <header className="project-head">
            <h2>{profile.name}</h2>
            <span className="tag">{HARNESS_LABEL[profile.harness]}</span>
            <span className="muted profile-dir">{profile.dir}</span>
          </header>
          <div className="profile-actions">
            <button onClick={() => void run(() => openProfileFolder(profile.id))}>Open folder</button>
            <button
              onClick={() =>
                void run(async () => {
                  onOpenSession(await profileTerminal(profile.id, false));
                  onChanged();
                })
              }
              title="A terminal in this folder, set up to use this profile"
            >
              Terminal
            </button>
            <button
              className="primary"
              onClick={() =>
                void run(async () => {
                  onOpenSession(await profileTerminal(profile.id, true));
                  onChanged();
                })
              }
              title="Runs the tool's own sign-in for this profile in a terminal"
            >
              Sign in
            </button>
            <button
              className="danger"
              onClick={() => {
                if (window.confirm(`Remove “${profile.name}” from Helm Core? Its folder and files stay untouched.`))
                  void run(async () => {
                    await removeProfile(profile.id);
                    onChanged();
                  });
              }}
            >
              Remove
            </button>
          </div>
          {error && <p role="alert" className="error">{error}</p>}
          <div role="tablist" aria-label="Profile" className="subtabs">
            <button role="tab" aria-selected={tab === "instructions"} onClick={() => setTab("instructions")}>
              {instructionsName}
            </button>
            <button role="tab" aria-selected={tab === "mcp"} onClick={() => setTab("mcp")}>
              MCP servers
            </button>
          </div>
          {tab === "instructions" ? <InstructionsPanel key={profile.id} profile={profile} /> : <McpPanel key={profile.id} profile={profile} />}
        </div>
      ) : (
        <p className="muted">No profiles yet. Add one found on this computer, or create a new one.</p>
      )}
    </div>
  );
}
