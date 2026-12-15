import { useEffect, useState } from "react";
import { api } from "../api";
import { notify } from "../ui/notify";
import { changedLines, shortPath, type Plugin, type Switch } from "./model";

export type Ask = { what: Switch; on: boolean; label: string; plugin?: Plugin };
type Preview = { path: string; before: string; after: string };

// Turning a skill or plugin on or off: the exact change to settings.json
// first, then the save.
export function SwitchDialog({ ask, dir, account, onClose, onDone }: { ask: Ask; dir: string; account: string; onClose: () => void; onDone: () => void }) {
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const verb = ask.on ? "Turn on" : "Turn off";
  const load = () => api.skillSwitchPreview(dir, ask.what, ask.on).then(setPreview, (e) => setError(String(e)));
  useEffect(() => { load(); }, []);

  const save = async () => {
    if (!preview) return;
    setBusy(true);
    try {
      await api.skillSwitchApply(dir, ask.what, ask.on, preview.before);
      onClose();
      onDone();
      notify(`${ask.label} turned ${ask.on ? "on" : "off"} for ${account}`);
    } catch (e) {
      // Most likely the file changed meanwhile: show the new change to approve.
      setError(String(e));
      setBusy(false);
      load();
    }
  };

  return (
    <div className="modal-back" onClick={onClose} onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div className="card modal" role="dialog" aria-modal="true" aria-label={`${verb} ${ask.label}`} onClick={(e) => e.stopPropagation()}>
        <h2>{verb} {ask.label}?</h2>
        {ask.plugin && (
          <p className="para">
            Claude Code can't switch single skills of a plugin, only the whole plugin: all {ask.plugin.skills} of its skills,
            and any commands, agents, hooks and MCP servers it brings.
          </p>
        )}
        {preview && (
          <>
            <span className="meta">Changes <span className="mono">{shortPath(preview.path)}</span></span>
            <pre className="change">
              {changedLines(preview.before, preview.after).map((l, i) => (
                <span key={i} className={l.sign === "+" ? "add" : l.sign === "-" ? "del" : undefined}>{l.sign} {l.text}{"\n"}</span>
              ))}
            </pre>
            <span className="meta">A backup of the file is saved next to it first.</span>
          </>
        )}
        {error && <span className="error" role="alert">{error}</span>}
        <div className="actions">
          <button className="btn" autoFocus onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={!preview || busy} onClick={save}>{verb}</button>
        </div>
      </div>
    </div>
  );
}
