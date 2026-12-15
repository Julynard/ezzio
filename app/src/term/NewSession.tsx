import { useEffect, useState } from "react";
import { api, type ConfigDirInfo } from "../api";
import type { TabTarget } from "./tabs";
import { useAccounts } from "../accounts/context";
import { Dropdown } from "../ui/Dropdown";
import { newSessionDir } from "../accounts/model";

export function NewSession({ onStart, onCancel }: { onStart: (t: TabTarget) => void; onCancel: () => void }) {
  const [dirs, setDirs] = useState<ConfigDirInfo[]>([]);
  const [recent, setRecent] = useState<[string, string][]>([]);
  const { accounts } = useAccounts();
  const [dir, setDir] = useState("");
  const [cwd, setCwd] = useState("");
  // An account picked by hand always wins over a folder rule.
  const [picked, setPicked] = useState(false);
  const [byRule, setByRule] = useState(false);
  useEffect(() => {
    api.configDirs().then(setDirs);
    api.recentFolders().then(setRecent);
  }, []);
  const ruleDir = (org: string | null) => (org ? accounts.find((a) => a.org === org)?.login_dir ?? null : null);
  // Until an account is picked by hand: the folder rule's account for the
  // typed folder, else the default.
  useEffect(() => {
    if (picked) return;
    let live = true;
    const folder = cwd.trim();
    (folder ? api.accountForFolder(folder) : Promise.resolve(null)).then((org) => {
      if (!live) return;
      const d = ruleDir(org);
      setByRule(!!d);
      setDir(d || newSessionDir(accounts, null) || dirs[0]?.path || "");
    }, () => {});
    return () => { live = false; };
  }, [cwd, picked, accounts, dirs]);
  const start = (configDir: string, folder: string) => onStart({ kind: "New", config_dir: configDir, cwd: folder.trim() || null });
  const startRecent = async (d: string, c: string) => {
    const org = picked ? null : await api.accountForFolder(c).catch(() => null);
    start(ruleDir(org) || dir || d, c);
  };
  return (
    <div className="modal-back" onClick={onCancel}>
      <div className="card modal" role="dialog" aria-label="New session" onClick={(e) => e.stopPropagation()}>
        <h2>New session</h2>
        <div className="cap">Recent folders</div>
        {recent.length === 0 && <span className="meta">No folders yet.</span>}
        {recent.map(([d, c]) => (
          <button key={d + c} className="side-item" onClick={() => startRecent(d, c)}>
            <span className="mono">{c}</span>
          </button>
        ))}
        <div className="cap">Other folder</div>
        <input className="field" placeholder="/home/you/project (blank: home folder)" value={cwd} onChange={(e) => setCwd(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && dir) start(dir, cwd); if (e.key === "Escape") onCancel(); }} />
        <div className="row-line">
          <span className="meta">Account</span>
          <Dropdown field label="Account" value={dir} onChange={(v) => { setDir(v); setPicked(true); setByRule(false); }}
            options={[
              ...accounts.filter((a) => a.login_dir).map((a) => ({ value: a.login_dir!, label: a.name, color: a.color, hint: a.is_default ? "Default" : undefined })),
              ...dirs.filter((d) => !accounts.some((a) => a.login_dir === d.path)).map((d) => ({
                value: d.path, label: d.label, hint: accounts.some((a) => a.extra_dirs.includes(d.path)) ? "Same account, other folder" : "Not signed in",
              })),
            ]} />
        </div>
        {byRule && <span className="meta">Picked by a folder rule.</span>}
        <div className="actions">
          <button className="btn" onClick={onCancel}>Cancel</button>
          <button className="btn primary" disabled={!dir} onClick={() => start(dir, cwd)}>Start</button>
        </div>
      </div>
    </div>
  );
}
