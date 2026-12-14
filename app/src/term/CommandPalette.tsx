import { useEffect, useMemo, useState } from "react";
import { api, type SlashCommand } from "../api";

export function CommandPalette({ tabId, configDir, onClose }: { tabId: number; configDir?: string; onClose: () => void }) {
  const [all, setAll] = useState<SlashCommand[]>([]);
  const [q, setQ] = useState("");
  const [i, setI] = useState(0);
  const [error, setError] = useState("");
  useEffect(() => {
    if (configDir) api.listCommands(configDir).then(setAll, (e) => setError(String(e)));
  }, [configDir]);
  const shown = useMemo(() => {
    const s = q.trim().toLowerCase().replace(/^\//, "");
    return s ? all.filter((c) => c.name.toLowerCase().includes(s) || c.description.toLowerCase().includes(s)) : all;
  }, [all, q]);
  useEffect(() => setI(0), [q]);
  const pick = (c: SlashCommand) => {
    api.writeTab(tabId, c.name).catch(() => {});
    onClose();
  };
  return (
    <div className="modal-back" onClick={onClose}>
      <div className="card modal palette" role="dialog" aria-label="All commands" onClick={(e) => e.stopPropagation()}>
        <input className="field" autoFocus placeholder="Type to filter commands" value={q} onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") onClose();
            if (e.key === "ArrowDown") { e.preventDefault(); setI((x) => Math.min(x + 1, shown.length - 1)); }
            if (e.key === "ArrowUp") { e.preventDefault(); setI((x) => Math.max(x - 1, 0)); }
            if (e.key === "Enter" && shown[i]) pick(shown[i]);
          }} />
        {error && <span className="error">{error}</span>}
        <div className="palette-list" role="listbox">
          {shown.map((c, n) => (
            <button key={c.name} role="option" aria-selected={n === i} className={n === i ? "side-item on" : "side-item"} onMouseEnter={() => setI(n)} onClick={() => pick(c)}>
              <span><span className="mono">{c.name}</span> <span className="meta">{c.description}</span></span>
              <span className="meta">{c.source === "yours" ? "yours" : ""}</span>
            </button>
          ))}
          {shown.length === 0 && <span className="meta">No commands match.</span>}
        </div>
      </div>
    </div>
  );
}
