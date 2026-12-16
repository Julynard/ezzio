// One xterm.js terminal per tab, kept alive while the tab exists so its
// scrollback survives switching tabs. Output that arrives before a terminal
// is shown waits here.
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Terminal } from "@xterm/xterm";
import { api, onPtyOutput } from "../api";

export type TermEntry = { term: Terminal; fit: FitAddon; search: SearchAddon; opened: boolean };

const entries = new Map<number, TermEntry>();
// Tabs shown in another window: this window's copy keeps up with the output
// but must not answer the terminal's queries (the other window does).
const muted = new Set<number>();

export function setMuted(id: number, on: boolean) {
  if (on) muted.add(id); else muted.delete(id);
}
let listening = false;

const THEME = {
  background: "#0F1115",
  foreground: "#E6E8EC",
  cursor: "#E8964A",
  selectionBackground: "#2A3550",
  black: "#1A1E26", red: "#F08C8C", green: "#7FD6A4", yellow: "#F5C08E", blue: "#8FB4FF",
  magenta: "#C9A2FF", cyan: "#7FD3E0", white: "#C9CDD4",
  brightBlack: "#5A606B", brightRed: "#F5A3A3", brightGreen: "#A7E8C9", brightYellow: "#FACC15",
  brightBlue: "#B9CEFF", brightMagenta: "#E2C6FF", brightCyan: "#A6E6EF", brightWhite: "#FFFFFF",
};

export function startListening() {
  if (listening) return;
  listening = true;
  onPtyOutput((id, data) => entry(id).term.write(data));
}

export function entry(id: number): TermEntry {
  let e = entries.get(id);
  if (!e) {
    const term = new Terminal({
      allowProposedApi: true,
      scrollback: 10_000,
      fontFamily: '"JetBrains Mono", Consolas, monospace',
      fontSize: 13,
      cursorBlink: true,
      theme: THEME,
    });
    const fit = new FitAddon();
    const search = new SearchAddon();
    term.loadAddon(fit);
    term.loadAddon(search);
    // Keystrokes and terminal replies (such as the cursor-position answer ConPTY waits for) go to the tab.
    term.onData((d) => { if (!muted.has(id)) api.writeTab(id, d).catch(() => {}); });
    e = { term, fit, search, opened: false };
    entries.set(id, e);
  }
  return e;
}

export function dispose(id: number) {
  entries.get(id)?.term.dispose();
  entries.delete(id);
}
