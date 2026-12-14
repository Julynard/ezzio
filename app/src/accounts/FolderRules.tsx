import { useEffect, useState } from "react";
import { api, onAccountsChanged, type FolderRule } from "../api";
import { useAccounts } from "./context";

// "Folder rules": new sessions in a folder (or below it) use a given account.
export function FolderRules() {
  const { accounts, byOrg } = useAccounts();
  const withLogin = accounts.filter((a) => a.login_dir);
  const [rules, setRules] = useState<FolderRule[]>([]);
  const [adding, setAdding] = useState(false);
  const [folder, setFolder] = useState("");
  const [org, setOrg] = useState("");
  const [error, setError] = useState("");
  const refresh = () => { api.listFolderRules().then(setRules, () => {}); };
  useEffect(() => {
    refresh();
    const sub = onAccountsChanged(refresh);
    return () => { sub.then((off) => off()); };
  }, []);

  const add = async () => {
    const chosen = org || withLogin[0]?.org;
    if (!folder.trim() || !chosen) return;
    try {
      await api.setFolderRule(folder, chosen);
      setFolder("");
      setAdding(false);
      setError("");
    } catch (e) {
      setError(String(e));
    }
  };

  if (withLogin.length < 2 && rules.length === 0) return null;
  return (
    <div className="folder-rules">
      <div className="row-line">
        <span className="cap">Folder rules</span>
        <button className="icon-mini" aria-label="New folder rule" onClick={() => { setAdding(!adding); setError(""); }}>+</button>
      </div>
      {rules.map((r) => (
        <div key={r.folder} className="row-line rule">
          <span className="meta"><span className="mono">{r.folder}</span> uses {byOrg(r.org)?.name ?? r.org.slice(0, 4)}</span>
          <button className="icon-mini" aria-label={`Remove the rule for ${r.folder}`} onClick={() => api.removeFolderRule(r.folder).catch((e) => setError(String(e)))}>×</button>
        </div>
      ))}
      {adding && (
        <>
          <input className="field" autoFocus placeholder="~/projects" value={folder} onChange={(e) => setFolder(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter") add(); if (e.key === "Escape") setAdding(false); }} />
          <div className="row-line">
            <select className="field" value={org || withLogin[0]?.org || ""} onChange={(e) => setOrg(e.target.value)}>
              {withLogin.map((a) => <option key={a.org} value={a.org}>{a.name}</option>)}
            </select>
            <button className="btn" onClick={add} disabled={!folder.trim()}>Add</button>
          </div>
        </>
      )}
      {error && <span className="error">{error}</span>}
    </div>
  );
}
