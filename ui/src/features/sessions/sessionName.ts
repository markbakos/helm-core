import type { KeyboardEvent, MouseEvent } from "react";
import type { Session } from "../../shared/api/types";

export const UNNAMED = "Unnamed Session";

export const displayName = (session: Session): string => session.name ?? UNNAMED;

/** Double-click, right-click and F2 all start renaming; the browser's context menu is replaced on the name only. */
export function renameTriggers(start: () => void) {
  return {
    onDoubleClick: (event: MouseEvent) => {
      event.preventDefault();
      start();
    },
    onContextMenu: (event: MouseEvent) => {
      event.preventDefault();
      start();
    },
    onKeyDown: (event: KeyboardEvent) => {
      if (event.key === "F2") {
        event.preventDefault();
        start();
      }
    },
    title: "Double-click, right-click or press F2 to rename",
  };
}
