import { useEffect, useState } from "react";

/** State remembered in this browser. Stored values that fail `isValid` are ignored, so stale or edited data cannot crash the app. */
export function usePersistentState<T>(key: string, initial: T, isValid: (value: unknown) => value is T) {
  const [value, setValue] = useState<T>(() => {
    try {
      const raw = window.localStorage.getItem(key);
      const parsed: unknown = raw === null ? undefined : JSON.parse(raw);
      return isValid(parsed) ? parsed : initial;
    } catch {
      return initial;
    }
  });

  useEffect(() => {
    try {
      window.localStorage.setItem(key, JSON.stringify(value));
    } catch {
      // Storage may be full or blocked; the app still works, it just forgets.
    }
  }, [key, value]);

  return [value, setValue] as const;
}

export const isBoolean = (value: unknown): value is boolean => typeof value === "boolean";
export const isStringArray = (value: unknown): value is string[] => Array.isArray(value) && value.every((item) => typeof item === "string");
export const isString = (value: unknown): value is string => typeof value === "string";
export const isNullableString = (value: unknown): value is string | null => value === null || typeof value === "string";
export const isBooleanRecord = (value: unknown): value is Record<string, boolean> =>
  typeof value === "object" && value !== null && !Array.isArray(value) && Object.values(value).every((item) => typeof item === "boolean");

/** Drops a remembered value, for state that must not outlive the thing it belonged to. */
export function forgetPersisted(key: string) {
  try {
    window.localStorage.removeItem(key);
  } catch {
    // Nothing to forget if storage is blocked.
  }
}
