import { useEffect, useState } from "react";
import { api, type AddPlan } from "../api";

// + Add account: a new Claude Code folder (optionally sharing your setup and
// sessions), then its sign-in in an Ezzio tab. Ezzio never sees the password.
export function AddAccountDialog({ onDone, onCancel }: { onDone: (configDir: string) => void; onCancel: () => void }) {
  const [name, setName] = useState("");
  const [shareSetup, setShareSetup] = useState(true);
  const [shareSessions, setShareSessions] = useState(false);
  const [plan, setPlan] = useState<AddPlan | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const account = { name, share_setup: shareSetup, share_sessions: shareSessions };

  useEffect(() => {
    if (!name.trim()) { setPlan(null); return; }
    const t = setTimeout(() => api.addAccountPreview(account).then((p) => { setPlan(p); setError(""); }, (e) => { setPlan(null); setError(String(e)); }), 200);
    return () => clearTimeout(t);
  }, [name, shareSetup, shareSessions]);

  const create = async () => {
    setBusy(true);
    try {
      onDone(await api.addAccountApply(account));
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  return (
    <div className="modal-back" onClick={onCancel}>
      <div className="card modal" role="dialog" aria-label="Add account" onClick={(e) => e.stopPropagation()}>
        <h2>Add account</h2>
        <span className="meta">Ezzio makes a separate Claude Code folder for it, then opens Claude Code there so you sign in with its own browser login. Ezzio never sees your password.</span>
        <input className="field" autoFocus placeholder="Name, for example Work" value={name} onChange={(e) => setName(e.target.value)} />
        <label className="row-line check"><span><input type="checkbox" checked={shareSetup} onChange={(e) => setShareSetup(e.target.checked)} /> Share my skills, commands, agents, CLAUDE.md and settings</span></label>
        <label className="row-line check"><span><input type="checkbox" checked={shareSessions} onChange={(e) => setShareSessions(e.target.checked)} /> Share one sessions folder (resume any session on either account)</span></label>
        {plan && (
          <div className="card">
            <div className="cap">Ezzio will</div>
            {plan.steps.map((s, i) => <span key={i} className="mono clip" title={s.argv.join(" ")}>{s.label}</span>)}
            <span className="meta">Then a tab opens in {plan.dir}. Sign in there.</span>
          </div>
        )}
        {error && <span className="error">{error}</span>}
        <div className="actions">
          <button className="btn" onClick={onCancel}>Cancel</button>
          <button className="btn primary" disabled={!plan || busy} onClick={create}>{busy ? "Creating…" : "Create and sign in"}</button>
        </div>
      </div>
    </div>
  );
}
