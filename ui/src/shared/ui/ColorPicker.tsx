import { useEffect, useRef, useState } from "react";
import { normalizeHex, randomPalette } from "../lib/color";

interface Props {
  /** The current colour as `#rrggbb`, or undefined for none. */
  value: string | undefined;
  label: string;
  /** An empty string means "no colour". */
  onChange: (color: string) => void;
}

/** A colour dot that opens ten fresh colours (two rows of five, ordered by hue) and a box for any hex code. */
export function ColorPicker({ value, label, onChange }: Props) {
  const [isOpen, setIsOpen] = useState(false);
  return (
    <span className="color-picker">
      <button className="color-dot" style={value ? { background: value } : undefined} aria-label={label} aria-expanded={isOpen} title={label} onClick={() => setIsOpen((open) => !open)} />
      {isOpen && (
        <Popover
          value={value}
          onPick={(color) => {
            setIsOpen(false);
            onChange(color);
          }}
          onClose={() => setIsOpen(false)}
        />
      )}
    </span>
  );
}

function Popover({ value, onPick, onClose }: { value: string | undefined; onPick: (color: string) => void; onClose: () => void }) {
  // Chosen once per opening, so each time brings a new set.
  const [colors, setColors] = useState(() => randomPalette());
  const [draft, setDraft] = useState(value ?? "");
  const ref = useRef<HTMLDivElement>(null);
  const custom = normalizeHex(draft);

  useEffect(() => {
    const handleOutside = (event: PointerEvent) => {
      if (ref.current && !ref.current.parentElement?.contains(event.target as Node)) onClose();
    };
    const handleKey = (event: KeyboardEvent) => event.key === "Escape" && onClose();
    document.addEventListener("pointerdown", handleOutside);
    document.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("pointerdown", handleOutside);
      document.removeEventListener("keydown", handleKey);
    };
  }, [onClose]);

  return (
    <div className="color-popover" ref={ref} role="dialog" aria-label="Choose a colour">
      <div className="color-grid">
        {colors.map((color) => (
          <button key={color} className="color-swatch" style={{ background: color }} aria-label={color} aria-pressed={color === value} title={color} onClick={() => onPick(color)} />
        ))}
      </div>
      <form
        className="color-custom"
        onSubmit={(event) => {
          event.preventDefault();
          if (custom) onPick(custom);
        }}
      >
        <input type="color" aria-label="Pick any colour" value={custom ?? "#888888"} onChange={(event) => setDraft(event.target.value)} />
        <input type="text" aria-label="Hex colour code" aria-invalid={draft !== "" && !custom} value={draft} onChange={(event) => setDraft(event.target.value)} placeholder="#3b82f6" spellCheck={false} />
        <button type="submit" disabled={!custom}>
          Set
        </button>
      </form>
      <div className="color-actions">
        <button className="link-button" onClick={() => setColors(randomPalette())}>
          Shuffle
        </button>
        <button className="link-button" onClick={() => onPick("")} disabled={!value}>
          No colour
        </button>
      </div>
    </div>
  );
}
