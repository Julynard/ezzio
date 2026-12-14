import { useEffect, useState } from "react";
import { api, type ConfigDirInfo } from "../api";
import type { TabTarget } from "./tabs";
import { useAccounts } from "../accounts/context";
import { newSessionDir } from "../accounts/model";

export function NewSession({ onStart, onCancel }: { onStart: (t: TabTarget) => void; onCancel: () => void }) {
  const [dirs, setDirs] = useState<ConfigDirInfo[]>([]);
  const [recent, setRecent] = useState<[string, string][]>([]);
  const { accounts } = useAccounts();
  const [dir, setDir] = useState("");
  const [cwd, setCwd] = useState("");
  useEffect(() => {
    api.configDirs().then((d) => { setDirs(d); setDir((cur) => cur || newSessionDir(accounts, null) || d[0]?.path || ""); });
    api.recentFolders().then(setRecent);
  }, []);
  const start = (configDir: string, folder: string) => onStart({ kind: "New", config_dir: configDir, cwd: folder.trim() || null });
  return (
    <div className="modal-back" onClick={onCancel}>
      <div className="card modal" role="dialog" aria-label="New session" onClick={(e) => e.stopPropagation()}>
        <h2>New session</h2>
        <div className="cap">Recent folders</div>
        {recent.length === 0 && <span className="meta">No folders yet.</span>}
        {recent.map(([d, c]) => (
          <button key={d + c} className="side-item" onClick={() => start(dir || d, c)}>
            <span className="mono">{c}</span>
          </button>
        ))}
        <div className="cap">Other folder</div>
        <input className="field" placeholder="/home/you/project (blank: home folder)" value={cwd} onChange={(e) => setCwd(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && dir) start(dir, cwd); if (e.key === "Escape") onCancel(); }} />
        <label className="row-line">
          <span className="meta">Account</span>
          <select className="field" value={dir} onChange={(e) => setDir(e.target.value)}>
            {accounts.filter((a) => a.login_dir).map((a) => <option key={a.org} value={a.login_dir!}>{a.name}{a.is_default ? " (default)" : ""}</option>)}
            {dirs.filter((d) => !accounts.some((a) => a.login_dir === d.path)).map((d) => (
              <option key={d.path} value={d.path}>{d.label}{accounts.some((a) => a.extra_dirs.includes(d.path)) ? " (same account, other folder)" : " (not signed in)"}</option>
            ))}
          </select>
        </label>
        <div className="actions">
          <button className="btn" onClick={onCancel}>Cancel</button>
          <button className="btn primary" disabled={!dir} onClick={() => start(dir, cwd)}>Start</button>
        </div>
      </div>
    </div>
  );
}
