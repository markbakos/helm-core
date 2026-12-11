/** Moves `dragged` into the slot `target` occupies, shifting the others. Unknown ids leave the order unchanged. */
export function takePlace(ids: string[], dragged: string, target: string): string[] {
  if (dragged === target || !ids.includes(dragged) || !ids.includes(target)) return ids;
  const rest = ids.filter((id) => id !== dragged);
  rest.splice(ids.indexOf(target), 0, dragged);
  return rest;
}

/** Moves one id a step earlier (-1) or later (1); stays put at the ends. */
export function nudge(ids: string[], id: string, step: -1 | 1): string[] {
  const from = ids.indexOf(id);
  const to = from + step;
  if (from === -1 || to < 0 || to >= ids.length) return ids;
  const next = [...ids];
  [next[from], next[to]] = [next[to] as string, next[from] as string];
  return next;
}
