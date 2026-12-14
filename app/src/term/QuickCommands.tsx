import { api } from "../api";

const QUICK = ["/usage", "/compact", "/context", "/model", "/clear", "/rewind"];

// Types a command into the terminal, the same as typing it yourself (no Enter).
// /usage also opens the simple usage view on the right (mockup).
export function QuickCommands({ tabId, alive, onAll, onTyped }: { tabId: number; alive: boolean; onAll: () => void; onTyped?: (c: string) => void }) {
  const type = (c: string) => { onTyped?.(c); api.writeTab(tabId, c).catch(() => {}); };
  return (
    <div className="quick" aria-label="Quick commands">
      <span className="cap">Quick commands</span>
      {QUICK.map((c) => (
        <button key={c} className="qc mono" disabled={!alive} onClick={() => type(c)}>{c}</button>
      ))}
      <button className="qc" disabled={!alive} onClick={onAll}>All commands · Ctrl /</button>
    </div>
  );
}
