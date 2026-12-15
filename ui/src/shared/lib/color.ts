import type { CSSProperties } from "react";

const HEX = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i;

/** `#rgb` or `#rrggbb` (the # is optional) as lowercase `#rrggbb`; null when it is not a colour. */
export function normalizeHex(text: string): string | null {
  const match = HEX.exec(text.trim());
  const hex = match?.[1]?.toLowerCase();
  if (!hex) return null;
  return `#${hex.length === 3 ? [...hex].map((c) => c + c).join("") : hex}`;
}

function hslToHex(hue: number, saturation: number, lightness: number): string {
  const s = saturation / 100;
  const l = lightness / 100;
  const channel = (n: number) => {
    const k = (n + hue / 30) % 12;
    const value = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(value * 255).toString(16).padStart(2, "0");
  };
  return `#${channel(0)}${channel(8)}${channel(4)}`;
}

/**
 * Ten fresh colours, different on every call yet always tidy: the hues are spread around the wheel with a
 * little jitter (so no two are alike), saturation and lightness stay in one pleasant band, and the result is
 * ordered by hue so it reads as a gradient rather than a jumble.
 */
export function randomPalette(count = 10): string[] {
  const step = 360 / count;
  const start = Math.random() * 360;
  return Array.from({ length: count }, (_, index) => (start + index * step + (Math.random() - 0.5) * step * 0.5 + 360) % 360)
    .sort((a, b) => a - b)
    .map((hue) => hslToHex(hue, 60 + Math.random() * 20, 50 + Math.random() * 10));
}

/** A project's colour: its own, else its section's. */
export function projectColors(projects: { id: string; color?: string; group?: string }[], groupColors: Record<string, string>): Record<string, string> {
  const colors: Record<string, string> = {};
  for (const p of projects) {
    const color = p.color ?? (p.group ? groupColors[p.group] : undefined);
    if (color) colors[p.id] = color;
  }
  return colors;
}

/** Sets `--tag`, the colour that the stylesheet paints on tiles, rows and terminal frames. */
export function tagStyle(color: string | undefined): CSSProperties | undefined {
  return color ? ({ "--tag": color } as CSSProperties) : undefined;
}
