import type { Theme } from "./themes";

export const findThemes = (all: Theme[], query: string) => all.filter((t) => t.name.toLowerCase().includes(query.trim().toLowerCase()));

// The theme an arrow key goes to, round at both ends.
export function step(found: Theme[], at: string, by: 1 | -1): string {
  if (found.length === 0) return at;
  const i = found.findIndex((t) => t.id === at);
  return found[i < 0 ? 0 : (i + by + found.length) % found.length].id;
}

// Ctrl+Alt+T. Not AltGr+T, which types a letter on some keyboards.
export const isThemeKey = (e: Pick<KeyboardEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "code"> & { getModifierState?: (k: string) => boolean }) =>
  e.ctrlKey && e.altKey && !e.shiftKey && !e.metaKey && e.code === "KeyT" && !e.getModifierState?.("AltGraph");
