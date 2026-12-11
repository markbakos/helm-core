import { useEffect, useRef } from "react";

interface Props {
  initial: string;
  onCommit: (name: string) => void;
  onCancel: () => void;
}

/** A one-line text box: Enter or leaving it saves, Escape discards. An empty name clears it. */
export function NameEditor({ initial, onCommit, onCancel }: Props) {
  const inputRef = useRef<HTMLInputElement>(null);
  const isDoneRef = useRef(false);

  useEffect(() => {
    inputRef.current?.select();
  }, []);

  const finish = (save: boolean) => {
    if (isDoneRef.current) return;
    isDoneRef.current = true;
    if (save && inputRef.current) onCommit(inputRef.current.value);
    else onCancel();
  };

  return (
    <input
      ref={inputRef}
      className="name-editor"
      defaultValue={initial}
      maxLength={80}
      autoFocus
      aria-label="Session name"
      onBlur={() => finish(true)}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === "Enter") finish(true);
        if (event.key === "Escape") finish(false);
      }}
    />
  );
}
