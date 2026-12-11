import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { FolderListing } from "../api/types";

interface Props {
  isOpen: boolean;
  title: string;
  /** Folder to start in; falls back to the home folder if it cannot be opened. */
  startPath?: string;
  onSelect: (path: string) => void;
  onClose: () => void;
}

/** Splits an absolute path into clickable breadcrumb segments. */
function breadcrumbs(path: string): { label: string; path: string }[] {
  const parts = path.split("/").filter(Boolean);
  return [{ label: "/", path: "/" }, ...parts.map((label, index) => ({ label, path: `/${parts.slice(0, index + 1).join("/")}` }))];
}

/** A folder browser backed by the daemon, because a web page cannot see real paths. */
export function FolderPicker({ isOpen, title, startPath, onSelect, onClose }: Props) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [listing, setListing] = useState<FolderListing | null>(null);
  const [target, setTarget] = useState<string | undefined>(undefined);
  const [showHidden, setShowHidden] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // After falling back to the home folder, the reason stays visible until the user navigates.
  const keepErrorRef = useRef(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (isOpen && !dialog.open) {
      setTarget(startPath?.trim() || undefined);
      dialog.showModal();
    }
    if (!isOpen && dialog.open) dialog.close();
  }, [isOpen, startPath]);

  useEffect(() => {
    if (!isOpen) return;
    const controller = new AbortController();
    const query = new URLSearchParams({ hidden: String(showHidden) });
    if (target) query.set("path", target);
    api<FolderListing>(`/browse?${query}`, { signal: controller.signal })
      .then((next) => {
        setListing(next);
        if (keepErrorRef.current) keepErrorRef.current = false;
        else setError(null);
      })
      .catch((failure: unknown) => {
        if (controller.signal.aborted) return;
        setError(errorMessage(failure));
        // A typed path that does not exist should not leave the picker empty.
        if (target) {
          keepErrorRef.current = true;
          setTarget(undefined);
        }
      });
    return () => controller.abort();
  }, [isOpen, target, showHidden]);

  return (
    <dialog ref={dialogRef} className="dialog picker" onClose={onClose} aria-labelledby="picker-title">
      <h2 id="picker-title">{title}</h2>
      {listing && (
        <nav aria-label="Current folder" className="crumbs">
          {breadcrumbs(listing.path).map((crumb, index, all) => (
            <button key={crumb.path} className="link-button" onClick={() => setTarget(crumb.path)} aria-current={index === all.length - 1 ? "location" : undefined}>
              {crumb.label}
            </button>
          ))}
        </nav>
      )}
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      <ul className="folder-list" aria-label="Folders">
        {listing?.parent && (
          <li>
            <button className="folder" onClick={() => setTarget(listing.parent ?? undefined)}>
              <span aria-hidden="true">↰</span> Up one level
            </button>
          </li>
        )}
        {listing?.entries.map((entry) => (
          <li key={entry.path}>
            <button className="folder" onClick={() => setTarget(entry.path)}>
              <span aria-hidden="true">▸</span> {entry.name}
              {entry.git && <span className="tag">git</span>}
              {entry.harness && <span className="tag">{entry.harness === "claude" ? "Claude Code" : "Codex"} profile</span>}
            </button>
          </li>
        ))}
        {listing && listing.entries.length === 0 && <li className="muted folder-empty">No folders here.</li>}
      </ul>
      {listing?.truncated && <p className="muted">Only the first folders are shown. Type the path instead, or open a deeper folder.</p>}
      <label className="choice">
        <input type="checkbox" checked={showHidden} onChange={(event) => setShowHidden(event.target.checked)} />
        Show hidden folders
      </label>
      <div className="dialog-actions">
        <button type="button" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="primary" disabled={!listing} onClick={() => listing && onSelect(listing.path)}>
          Select this folder
        </button>
      </div>
    </dialog>
  );
}
