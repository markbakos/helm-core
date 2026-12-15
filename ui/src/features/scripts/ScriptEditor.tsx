import { isString, usePersistentState } from "../../shared/hooks/usePersistentState";
import type { Script, ScriptStep } from "../../shared/api/types";

interface Props {
  initial: Script;
  /** Where the unsaved edits are remembered. */
  draftKey: string;
  onSave: (script: Script) => void;
  onCancel: () => void;
  onDelete?: () => void;
}

const isSteps = (v: unknown): v is ScriptStep[] =>
  Array.isArray(v) && v.length > 0 && v.every((s) => typeof s === "object" && s !== null && typeof s.command === "string" && typeof s.delay_secs === "number");

const BLANK_STEP: ScriptStep = { command: "", delay_secs: 0 };

/** Edits one script: a name and the commands to run, in order. */
export function ScriptEditor({ draftKey, initial, onSave, onCancel, onDelete }: Props) {
  const [name, setName] = usePersistentState(`${draftKey}.name`, initial.name, isString);
  const [steps, setSteps] = usePersistentState<ScriptStep[]>(`${draftKey}.steps`, initial.steps.length > 0 ? initial.steps : [BLANK_STEP], isSteps);

  const change = (index: number, patch: Partial<ScriptStep>) => setSteps((all) => all.map((step, i) => (i === index ? { ...step, ...patch } : step)));
  const move = (index: number, by: -1 | 1) =>
    setSteps((all) => {
      const target = index + by;
      if (target < 0 || target >= all.length) return all;
      const next = [...all];
      next.splice(target, 0, ...next.splice(index, 1));
      return next;
    });
  const canSave = name.trim() !== "" && steps.every((step) => step.command.trim() !== "");

  return (
    <form
      className="script-editor"
      onSubmit={(event) => {
        event.preventDefault();
        if (canSave) onSave({ ...initial, name, steps });
      }}
    >
      <label>
        Name
        <input type="text" value={name} onChange={(event) => setName(event.target.value)} placeholder="Backend dev" autoFocus />
      </label>
      <ol className="script-steps">
        {steps.map((step, index) => (
          <li key={index} className="script-step">
            <label>
              Command {steps.length > 1 ? index + 1 : ""}
              <input type="text" value={step.command} onChange={(event) => change(index, { command: event.target.value })} placeholder="npm run start:dev" spellCheck={false} />
            </label>
            <label>
              Stop with
              <input type="text" value={step.stop ?? ""} onChange={(event) => change(index, { stop: event.target.value })} placeholder="Ctrl+C (or a command)" spellCheck={false} />
            </label>
            {index < steps.length - 1 && (
              <label>
                Wait before next (s)
                <input type="number" min={0} max={300} value={step.delay_secs} onChange={(event) => change(index, { delay_secs: Math.max(0, Number(event.target.value) || 0) })} />
              </label>
            )}
            <span className="script-step-actions">
              <button type="button" onClick={() => move(index, -1)} disabled={index === 0} aria-label={`Move command ${index + 1} up`}>
                ↑
              </button>
              <button type="button" onClick={() => move(index, 1)} disabled={index === steps.length - 1} aria-label={`Move command ${index + 1} down`}>
                ↓
              </button>
              <button type="button" onClick={() => setSteps((all) => all.filter((_, i) => i !== index))} disabled={steps.length === 1} aria-label={`Remove command ${index + 1}`}>
                ×
              </button>
            </span>
          </li>
        ))}
      </ol>
      <div className="script-editor-actions">
        <button type="button" onClick={() => setSteps((all) => [...all, BLANK_STEP])}>
          Add command
        </button>
        <span className="spacer" />
        {onDelete && (
          <button type="button" className="danger" onClick={onDelete}>
            Delete
          </button>
        )}
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
        <button type="submit" className="primary" disabled={!canSave}>
          Save
        </button>
      </div>
    </form>
  );
}
