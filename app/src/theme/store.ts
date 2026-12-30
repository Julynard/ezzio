// The chosen theme. Kept in localStorage, which every Ezzio window shares:
// the others hear of a change through the "storage" event.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useSyncExternalStore } from "react";
import { byId, THEMES, type Kind, type Theme } from "./themes";

export type Choice = { mode: "one" | "match"; one: string; light: string; dark: string };
const KEY = "ezzio.theme";
export const DEFAULT: Choice = { mode: "one", one: "ezzio-dark", light: "ezzio-light", dark: "ezzio-dark" };

// Anything unknown (a theme from a newer Ezzio, a damaged value) becomes the
// default, so the window always has colours.
export function parseChoice(raw: string | null): Choice {
  let v: Partial<Record<keyof Choice, unknown>> = {};
  try { v = JSON.parse(raw ?? "") ?? {}; } catch { /* the default */ }
  const known = (id: unknown, kind?: Kind) => typeof id === "string" && THEMES.some((t) => t.id === id && (!kind || t.kind === kind)) ? id : null;
  return {
    mode: v.mode === "match" ? "match" : "one",
    one: known(v.one) ?? DEFAULT.one, light: known(v.light, "light") ?? DEFAULT.light, dark: known(v.dark, "dark") ?? DEFAULT.dark,
  };
}

export function resolve(c: Choice, windowsDark: boolean): Theme {
  return byId(c.mode === "match" ? (windowsDark ? c.dark : c.light) : c.one) ?? THEMES[0];
}

// Picking a theme: with "Match Windows", it takes the place of its own kind.
export const withTheme = (c: Choice, t: Theme): Choice => (c.mode === "match" ? { ...c, [t.kind]: t.id } : { ...c, one: t.id });

export type State = { choice: Choice; theme: Theme };
let state: State = { choice: DEFAULT, theme: THEMES[0] };
let trying: string | null = null;
const listeners = new Set<() => void>();
let system: MediaQueryList | null = null;

function paint() {
  const choice = state.choice;
  const theme = (trying && byId(trying)) || resolve(choice, system?.matches ?? true);
  state = { choice, theme };
  const root = document.documentElement;
  for (const [k, v] of Object.entries(theme.colors)) root.style.setProperty(`--${k}`, v);
  root.style.setProperty("color-scheme", theme.kind);
  // Account and group colours are bright; as text on a light ground they are
  // darkened (see ink()).
  root.style.setProperty("--ink", theme.kind === "light" ? "46%" : "100%");
  listeners.forEach((l) => l());
}

// The title bar follows the theme. "Match Windows" leaves it to Windows, and
// has to: a window with a theme of its own no longer reports Windows'.
function paintTitleBar() {
  try {
    getCurrentWindow().setTheme(state.choice.mode === "match" ? null : resolve(state.choice, true).kind).catch(() => {});
  } catch { /* not in a Tauri window */ }
}

export function startTheme() {
  system = window.matchMedia("(prefers-color-scheme: dark)");
  system.addEventListener("change", paint);
  const read = () => { state = { ...state, choice: parseChoice(localStorage.getItem(KEY)) }; paint(); paintTitleBar(); };
  window.addEventListener("storage", (e) => { if (e.key === KEY || e.key === null) read(); });
  read();
}

export function choose(choice: Choice) {
  trying = null;
  localStorage.setItem(KEY, JSON.stringify(choice));
  state = { ...state, choice };
  paint();
  paintTitleBar();
}

/** Shows a theme without choosing it; null goes back to the chosen one. */
export function tryOut(id: string | null) {
  trying = id;
  paint();
}

export const themeNow = () => state;
export const onTheme = (l: () => void) => { listeners.add(l); return () => { listeners.delete(l); }; };
export const useTheme = () => useSyncExternalStore(onTheme, themeNow);

/** An account's or group's colour, readable as text in every theme. */
export const ink = (color: string) => `color-mix(in srgb, ${color} var(--ink), #000)`;
