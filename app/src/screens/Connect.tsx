import { useEffect, useState } from "react";
import { api, onDirsReady, type ConnectItem } from "../api";
import { AccountsSettings } from "../accounts/AccountsSettings";
import { FolderRules } from "../accounts/FolderRules";
import { notify } from "../ui/notify";
import { Appearance } from "../theme/Appearance";
import { MachineSetup } from "../machine/Machine";
import { TransferSettings } from "../transfer/Transfer";
import { StorageSettings } from "./Storage";

type Pending = { path: string; kind: "connect" | "disconnect"; before: string; after: string };

// Each Claude Code folder with Connect… / Disconnect… and the exact change
// shown before anything is saved. Used by Settings and by first-run setup.
export function ConnectList() {
  const [items, setItems] = useState<ConnectItem[]>([]);
  const [pending, setPending] = useState<Pending | null>(null);
  const [message, setMessage] = useState("");

  const load = async () => {
    try {
      setItems(await api.connectPreview());
    } catch (e) {
      setMessage(`Couldn't read your Claude Code folders: ${String(e)}`);
    }
  };
  useEffect(() => {
    load();
    // Folders can turn up after the window opens (discovery waits on WSL).
    const sub = onDirsReady(load);
    return () => { sub.then((off) => off()); };
  }, []);

  const confirm = async () => {
    if (!pending) return;
    try {
      const backup = pending.kind === "connect"
        ? await api.connectApply(pending.path, pending.before)
        : await api.disconnectApply(pending.path, pending.before);
      setMessage(backup ? `Done. Backup saved as ${backup}` : "Nothing needed changing.");
    } catch (e) {
      setMessage(
        String(e).includes("changed since")
          ? "Not changed: settings.json was edited after you opened the preview. Review the new change and try again."
          : `Not changed: ${String(e)}`,
      );
    }
    setPending(null);
    load();
  };

  return (
    <>
      {message && <p className="notice" role="status">{message}</p>}
      {items.length === 0 && <p className="meta">No Claude Code folders found yet.</p>}
      {items.map((it) => (
        <section key={it.settings_path} className="card">
          <div className="row between">
            <span>
              <span className="title">{it.label}</span>
              <span className="meta mono">{it.settings_path}</span>
            </span>
            {!it.supported ? (
              <span className="meta">Coming in a later version</span>
            ) : it.error ? (
              <span className="meta">{it.error}</span>
            ) : it.installed ? (
              <span className="row">
                <span className="ok">Connected</span>
                <button className="btn" onClick={async () => {
                  try {
                    const [before, after] = await api.disconnectPreview(it.settings_path);
                    setPending({ path: it.settings_path, kind: "disconnect", before, after });
                  } catch (e) {
                    setMessage(`Can't read settings.json: ${String(e)}`);
                  }
                }}>Disconnect…</button>
              </span>
            ) : (
              <button className="btn primary" onClick={() =>
                setPending({ path: it.settings_path, kind: "connect", before: it.install_before, after: it.install_after })
              }>Connect…</button>
            )}
          </div>
        </section>
      ))}

      {pending && (
        <section className="card" role="dialog" aria-label="Review the change">
          <h2>{pending.kind === "connect" ? "Connect Ezzio?" : "Disconnect Ezzio?"}</h2>
          <div className="diff">
            <div><span className="cap">Now</span><pre>{pending.before || "(empty file)"}</pre></div>
            <div><span className="cap">After</span><pre>{pending.after}</pre></div>
          </div>
          {/ezzio-hook\.exe statusline [0-9a-f]+/.test(pending.after) && (
            <p className="meta">Your own status line command is kept inside Ezzio's, written as hex so Git Bash and PowerShell both run it unchanged. Disconnect gives it back as it was.</p>
          )}
          <div className="row">
            <button className="btn" onClick={() => setPending(null)}>Cancel</button>
            <button className="btn primary" onClick={confirm}>Save change</button>
          </div>
        </section>
      )}
    </>
  );
}

export function ConnectIntro() {
  return (
    <p className="meta">
      Ezzio adds two things to each folder's settings.json: a hook so it knows when a session finishes, and a wrapper around your status line so it can show model, context and plan usage. Your status line looks exactly the same.
      You'll see the exact change first, and a backup is saved before anything is written.
    </p>
  );
}

export const onWindows = navigator.userAgent.includes("Windows");

/** Start with Windows, changed at once (Settings). */
export function StartWithWindows() {
  const [on, setOn] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { api.getAutostart().then(setOn, () => setOn(false)); }, []);
  if (!onWindows || on === null) return null;
  const change = (next: boolean) => {
    setError(null);
    api.setAutostart(next).then(() => { setOn(next); notify(next ? "Ezzio will start with Windows" : "Ezzio won't start with Windows"); }, (e) => setError(String(e)));
  };
  return (
    <section className="screen-section">
      <h2>Startup</h2>
      <label className="row">
        <input type="checkbox" checked={on} onChange={(e) => change(e.target.checked)} />
        Start Ezzio when Windows starts (it opens in the tray)
      </label>
      {error && <p className="notice" role="alert">{error}</p>}
    </section>
  );
}

export function Connect() {
  return (
    <div className="screen">
      <Appearance />
      <StartWithWindows />
      <MachineSetup />
      <StorageSettings />
      <TransferSettings />
      <AccountsSettings />
      <FolderRules />
      <h1>Connect to Claude Code</h1>
      <ConnectIntro />
      <ConnectList />
    </div>
  );
}
