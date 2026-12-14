import { api } from "../api";
import { useLive } from "../usage/useLive";
import { quickCommands } from "./quick";

// Types a command into the terminal, the same as typing it yourself (no Enter).
// /usage also opens the simple usage view on the right (mockup).
export function QuickCommands({ tabId, alive, onAll, onTyped }: { tabId: number; alive: boolean; onAll: () => void; onTyped?: (c: string) => void }) {
  const type = (c: string) => { onTyped?.(c); api.writeTab(tabId, c).catch(() => {}); };
  // The commands you used last (from Claude Code's prompt history), newest first.
  const QUICK = quickCommands(useLive(() => api.recentCommands(), []) ?? []);
  return (
    <div className="quick" aria-label="Quick commands">
      <span className="cap">Recent commands</span>
      {QUICK.map((c) => (
        <button key={c} className="qc mono" disabled={!alive} onClick={() => type(c)}>{c}</button>
      ))}
      <button className="qc" disabled={!alive} onClick={onAll}>All commands · Ctrl /</button>
    </div>
  );
}
