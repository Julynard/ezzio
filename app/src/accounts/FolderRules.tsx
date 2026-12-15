import { useEffect, useState } from "react";
import { api, onAccountsChanged, type FolderRule } from "../api";
import { Dropdown } from "../ui/Dropdown";
import { act, notify } from "../ui/toasts";
import { useAccounts } from "./context";

// Settings › Folder rules: new sessions in a folder (or below it) use a given account.
export function FolderRules() {
  const { accounts, byOrg } = useAccounts();
  const withLogin = accounts.filter((a) => a.login_dir);
  const [rules, setRules] = useState<FolderRule[]>([]);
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
      notify(`Folder rule saved: ${folder.trim()} uses ${byOrg(chosen)?.name ?? "that account"}`);
      setFolder("");
      setError("");
    } catch (e) {
      setError(String(e));
    }
  };

  if (withLogin.length < 2 && rules.length === 0) return null;
  return (
    <section className="screen-section">
      <h2>Folder rules</h2>
      <span className="meta">New sessions started in a folder, or anywhere below it, use the account you pick here.</span>
      {rules.length > 0 && (
        <div className="card">
          {rules.map((r) => (
            <div key={r.folder} className="row-line">
              <span><span className="mono">{r.folder}</span> <span className="meta">uses</span> {byOrg(r.org)?.name ?? r.org.slice(0, 4)}</span>
              <button className="linkish danger" aria-label={`Remove the rule for ${r.folder}`} onClick={() => act(() => api.removeFolderRule(r.folder), `Folder rule removed: ${r.folder}`)}>Remove</button>
            </div>
          ))}
        </div>
      )}
      <form className="inline-form" onSubmit={(e) => { e.preventDefault(); add(); }}>
        <input className="field grow-field" aria-label="Folder" placeholder="~/projects" value={folder} onChange={(e) => setFolder(e.target.value)} />
        <Dropdown field label="Account" value={org || withLogin[0]?.org || ""} onChange={setOrg}
          options={withLogin.map((a) => ({ value: a.org, label: a.name, color: a.color }))} />
        <button className="btn" disabled={!folder.trim()}>Add rule</button>
      </form>
      {error && <span className="error" role="alert">{error}</span>}
    </section>
  );
}
