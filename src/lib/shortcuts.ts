import type { KeyboardShortcuts } from "../types";

export const DEFAULT_SHORTCUTS: KeyboardShortcuts = {
  openSettings: "Ctrl+,",
  toggleTheme: "Ctrl+Shift+T",
  focusUrl: "Ctrl+L",
  pasteAndAnalyze: "Ctrl+Shift+V",
  startDownload: "Ctrl+Enter",
};

const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta"]);

function normalizeKeyName(key: string): string {
  if (key === " ") return "Space";
  if (key === "Escape") return "Esc";
  if (key.length === 1) return key.toUpperCase();
  return key;
}

/**
 * Converts a KeyboardEvent into a normalized shortcut string like "Ctrl+Shift+T".
 * Returns null if only a modifier key was pressed.
 */
export function eventToShortcut(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;

  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.shiftKey) parts.push("Shift");
  if (e.altKey) parts.push("Alt");

  parts.push(normalizeKeyName(e.key));
  return parts.join("+");
}

/**
 * Returns true if the shortcut uses Ctrl or Alt (safe to trigger while typing in an input).
 */
export function hasPrimaryModifier(binding: string): boolean {
  const parts = (binding || "")
    .split("+")
    .map((p) => p.trim().toLowerCase());
  return parts.includes("ctrl") || parts.includes("alt");
}

/**
 * Returns true if the keyboard event target is a text-entry control.
 */
export function isEditableTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== "object") return false;
  const el = target as {
    tagName?: string;
    isContentEditable?: boolean;
  };
  if (el.isContentEditable) return true;
  const tag = (el.tagName || "").toUpperCase();
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
}

/**
 * Checks whether a KeyboardEvent matches a stored shortcut string.
 */
export function matchesShortcut(
  e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">,
  binding: string
): boolean {
  const trimmed = (binding || "").trim();
  if (!trimmed) return false;
  const pressed = eventToShortcut(e as KeyboardEvent);
  if (!pressed) return false;
  return pressed.toLowerCase() === trimmed.toLowerCase();
}
