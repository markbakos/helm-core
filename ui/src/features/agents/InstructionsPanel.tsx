import { useCallback, useEffect, useState } from "react";
import { isNullableString, usePersistentState } from "../../shared/hooks/usePersistentState";
import { errorMessage } from "../../shared/api/client";
import type { Profile } from "../../shared/api/types";
import { fetchInstructions, saveInstructions, type Instructions } from "./agentsApi";

/** Edits the profile's instructions file: AGENTS.md for Codex, CLAUDE.md for Claude Code. */
export function InstructionsPanel({ profile }: { profile: Profile }) {
  const [loaded, setLoaded] = useState<Instructions | null>(null);
  // Unsaved edits are remembered per profile; null means "as on disk".
  const [draft, setDraft] = usePersistentState<string | null>(`helm-core.instructions-draft.${profile.id}`, null, isNullableString);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [isBusy, setIsBusy] = useState(false);

  const text = draft ?? loaded?.text ?? "";

  const load = useCallback(
    async (signal?: AbortSignal) => {
      try {
        const next = await fetchInstructions(profile.id, signal);
        setLoaded(next);
        setError(null);
      } catch (failure) {
        if (!signal?.aborted) setError(errorMessage(failure));
      }
    },
    [profile.id],
  );

  useEffect(() => {
    const controller = new AbortController();
    setLoaded(null);
    setNotice(null);
    void load(controller.signal);
    return () => controller.abort();
  }, [load]);

  const handleSave = async () => {
    if (!loaded) return;
    setIsBusy(true);
    setError(null);
    setNotice(null);
    try {
      const saved = await saveInstructions(profile.id, text, loaded.modified_ms);
      setLoaded({ ...loaded, exists: true, text, modified_ms: saved.modified_ms });
      setDraft(null);
      setNotice("Saved.");
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setIsBusy(false);
    }
  };

  if (!loaded) return error ? <p role="alert" className="error">{error}</p> : <p className="muted">Loading…</p>;
  const isDirty = text !== loaded.text;
  return (
    <section className="instructions" aria-label="Instructions">
      <p className="muted">
        <code>{loaded.path}</code>
        {!loaded.exists && " — does not exist yet; saving creates it."}
      </p>
      <textarea className="instructions-text" value={text} onChange={(event) => setDraft(event.target.value === loaded.text ? null : event.target.value)} spellCheck={false} aria-label={`Contents of ${loaded.path}`} />
      <div className="instructions-actions">
        <button className="primary" disabled={!isDirty || isBusy} onClick={() => void handleSave()}>
          Save
        </button>
        <button disabled={isBusy} onClick={() => { setDraft(null); void load(); }} title={isDirty ? "Throws away your edits" : undefined}>
          Reload
        </button>
        {isDirty && <span className="muted">Unsaved changes</span>}
        {notice && !isDirty && <span role="status" className="hint">{notice}</span>}
      </div>
      {error && <p role="alert" className="error">{error}</p>}
    </section>
  );
}
