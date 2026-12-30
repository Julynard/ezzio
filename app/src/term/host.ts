// One xterm.js terminal per tab, kept alive while the tab exists so its
// scrollback survives switching tabs. Output that arrives before a terminal
// is shown waits here.
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal } from "@xterm/xterm";
import { useSyncExternalStore } from "react";
import { api, onPtyOutput } from "../api";
import { onTheme, themeNow } from "../theme/store";
import { terminal } from "../theme/themes";
import { termTitle } from "./tabs";
import { handledByEzzio } from "./keys";
import { ECHO_MS, REDRAW_MS, fresh, isBusy, noteOutput, quiet, type Activity } from "./activity";

export type TermEntry = { term: Terminal; fit: FitAddon; search: SearchAddon; opened: boolean };

const entries = new Map<number, TermEntry>();
// Tabs shown in another window: this window's copy keeps up with the output
// but must not answer the terminal's queries (the other window does).
const muted = new Set<number>();

export function setMuted(id: number, on: boolean) {
  if (on) muted.add(id); else muted.delete(id);
}
let listening = false;

// Every open terminal takes a new theme at once.
onTheme(() => {
  const { theme, contrast } = terminal(themeNow().theme);
  for (const { term } of entries.values()) {
    if (term.options.theme?.background === theme.background && term.options.theme?.cursor === theme.cursor) continue;
    term.options.theme = theme;
    term.options.minimumContrastRatio = contrast;
  }
});

export function startListening() {
  if (listening) return;
  listening = true;
  onPtyOutput((id, data) => {
    entry(id).term.write(data);
    if (noteOutput(act(id), Date.now()) && !busy.has(id)) recheck();
  });
}

// Which tabs are working right now, for the dots in the tab strip. Listeners
// hear only when a tab starts or stops working, not on every chunk of output.
const activity = new Map<number, Activity>();
let busy: ReadonlySet<number> = new Set();
const busyListeners = new Set<() => void>();
let busyTimer: number | undefined;

const act = (id: number) => {
  let a = activity.get(id);
  if (!a) activity.set(id, (a = fresh()));
  return a;
};

function recheck() {
  const now = Date.now();
  const next = new Set([...activity].filter(([, a]) => isBusy(a, now)).map(([id]) => id));
  if (next.size !== busy.size || [...next].some((id) => !busy.has(id))) {
    busy = next;
    busyListeners.forEach((l) => l());
  }
  if (next.size > 0 && busyTimer === undefined) busyTimer = window.setInterval(recheck, 300);
  if (next.size === 0 && busyTimer !== undefined) { clearInterval(busyTimer); busyTimer = undefined; }
}

/** Resizing makes Claude Code redraw the screen; that isn't work. */
export function resized(id: number) {
  quiet(act(id), Date.now(), REDRAW_MS);
}

// The title Claude Code gives its terminal (the conversation's topic), per tab.
let titles: ReadonlyMap<number, string> = new Map();
const titleListeners = new Set<() => void>();
function setTitle(id: number, title: string | null) {
  if ((titles.get(id) ?? null) === title) return;
  const next = new Map(titles);
  if (title) next.set(id, title); else next.delete(id);
  titles = next;
  titleListeners.forEach((l) => l());
}

export function useTermTitles(): ReadonlyMap<number, string> {
  return useSyncExternalStore((l) => { titleListeners.add(l); return () => titleListeners.delete(l); }, () => titles);
}

export function useBusyTabs(): ReadonlySet<number> {
  return useSyncExternalStore((l) => { busyListeners.add(l); return () => busyListeners.delete(l); }, () => busy);
}

// Ctrl+click opens a link in the browser used last. Only web links: the
// terminal shows whatever a program prints. A link that is both an OSC 8
// hyperlink and plain text would fire twice.
const isWeb = (url: string) => /^https?:\/\//i.test(url);
let lastLink = { url: "", at: 0 };
function openLink(term: Terminal, ev: MouseEvent, url: string) {
  if (!(ev.ctrlKey || ev.metaKey) || !isWeb(url)) return;
  const now = Date.now();
  if (url === lastLink.url && now - lastLink.at < 500) return;
  lastLink = { url, at: now };
  api.openUrl(url).catch((err) => term.write(`\r\n[Ezzio: couldn't open the link: ${String(err)}]\r\n`));
}

// Terminals with the mouse over a web link.
const onWebLink = new WeakSet<Terminal>();
const linkTip = (term: Terminal, url: string | null) => {
  // Other links, such as file paths, are left to Claude Code.
  const web = url !== null && isWeb(url);
  if (web) onWebLink.add(term); else onWebLink.delete(term);
  if (term.element) term.element.title = web ? "Ctrl+click to open in your browser" : "";
};

export function entry(id: number): TermEntry {
  let e = entries.get(id);
  if (!e) {
    const term: Terminal = new Terminal({
      allowProposedApi: true,
      // OSC 8 hyperlinks, as Claude Code prints them.
      linkHandler: { activate: (ev, url) => openLink(term, ev, url), hover: (_, url) => linkTip(term, url), leave: () => linkTip(term, null) },
      scrollback: 10_000,
      fontFamily: '"JetBrains Mono", Consolas, monospace',
      fontSize: 13,
      cursorBlink: true,
      theme: terminal(themeNow().theme).theme,
      minimumContrastRatio: terminal(themeNow().theme).contrast,
    });
    const fit = new FitAddon();
    const search = new SearchAddon();
    term.loadAddon(fit);
    term.loadAddon(search);
    // Plain-text URLs.
    term.loadAddon(new WebLinksAddon((ev, url) => openLink(term, ev, url), { hover: (_, url) => linkTip(term, url), leave: () => linkTip(term, null) }));
    // Keystrokes and terminal replies (such as the cursor-position answer ConPTY waits for) go to the tab.
    term.onTitleChange((raw) => setTitle(id, termTitle(raw) || null));
    term.onData((d) => {
      if (handledByEzzio(d, onWebLink.has(term))) return;
      quiet(act(id), Date.now(), ECHO_MS);
      if (!muted.has(id)) api.writeTab(id, d).catch(() => {});
    });
    e = { term, fit, search, opened: false };
    entries.set(id, e);
  }
  return e;
}

export function dispose(id: number) {
  entries.get(id)?.term.dispose();
  entries.delete(id);
  activity.delete(id);
  recheck();
  setTitle(id, null);
}
