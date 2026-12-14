import { api } from "../api";

const QUICK = ["/usage", "/compact", "/context", "/model", "/clear", "/rewind"];

// Types a command into the terminal, the same as typing it yourself (no Enter).
export function QuickCommands({ tabId, alive, onAll }: { tabId: number; alive: boolean; onAll: () => void }) {
  const type = (c: string) => api.writeTab(tabId, c).catch(() => {});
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
