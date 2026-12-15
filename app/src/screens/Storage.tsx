import { useEffect, useState } from "react";
import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { api, type StorageInfo } from "../api";

const gb = (n: number) => `${(n / 1024 ** 3).toFixed(1)} GB`;
const mb = (n: number) => `${Math.max(1, Math.round(n / 1024 ** 2))} MB`;

// Settings › Storage: where Ezzio keeps its data, and moving it. A move
// copies everything, switches over and restarts Ezzio; the old folder stays.
export function StorageSettings() {
  const [info, setInfo] = useState<StorageInfo | null>(null);
  const [target, setTarget] = useState("");
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => { api.storageInfo().then(setInfo, (e) => setError(String(e))); }, []);
  if (!info?.data_dir) return null;

  const browse = async () => {
    const picked = await pickFolder({ directory: true, multiple: false, title: "Move Ezzio's data to…", defaultPath: target || info.data_dir || undefined })
      .catch((e) => { setError(String(e)); return null; });
    if (typeof picked === "string") { setTarget(picked); setConfirming(false); setError(""); }
  };
  const move = () => {
    setBusy(true);
    setError("");
    // On success Ezzio restarts, so only a failure comes back here.
    api.moveDataDir(target).catch((e) => { setError(String(e)); setBusy(false); setConfirming(false); });
  };

  return (
    <section className="screen-section">
      <h2>Storage</h2>
      <p className="meta">
        Ezzio keeps its data in <span className="mono">{info.data_dir}</span> ({mb(info.size)}).
      </p>
      <div className="inline-form">
        <input className="field clickable grow-field" readOnly value={target} placeholder="Pick a new folder…" onClick={browse} aria-label="New data folder" />
        <button className="btn" onClick={browse} disabled={busy}>Browse…</button>
        {info.drives.map((d) => (
          <span key={d.root} className="meta">{d.root} {gb(d.free)} free</span>
        ))}
      </div>
      {target && !confirming && (
        <button className="btn primary" onClick={() => setConfirming(true)} disabled={busy}>Move here…</button>
      )}
      {confirming && (
        <div className="card" role="dialog" aria-label="Move Ezzio's data">
          <p>
            Ezzio copies its data ({mb(info.size)}) to <span className="mono">{target}</span>, switches to it and restarts.
            The old folder stays as it is: delete it yourself once Ezzio works from the new one.
          </p>
          <div className="row">
            <button className="btn" onClick={() => setConfirming(false)} disabled={busy}>Cancel</button>
            <button className="btn primary" onClick={move} disabled={busy}>{busy ? "Moving…" : "Move and restart"}</button>
          </div>
        </div>
      )}
      {error && <p className="notice" role="alert">{error}</p>}
    </section>
  );
}
