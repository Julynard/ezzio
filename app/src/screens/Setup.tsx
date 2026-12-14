import { useEffect, useState } from "react";
import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { api, onDirsReady, type ConfigDirInfo, type SetupState } from "../api";
import { useAccounts } from "../accounts/context";
import { AccountsSettings } from "../accounts/AccountsSettings";
import { useTerm } from "../term/context";
import { ConnectIntro, ConnectList, onWindows } from "./Connect";

const STEPS = ["Storage", "Sources", "Accounts", "Connect"];

const gb = (bytes: number) => `${Math.round(bytes / 1e9)} GB free`;

// Windows' own folder picker; null when cancelled.
async function browse(title: string, start: string): Promise<string | null> {
  const picked = await pickFolder({ directory: true, multiple: false, title, defaultPath: start || undefined });
  return typeof picked === "string" ? picked : null;
}

// First-run setup (spec §7): where data goes, where Claude Code runs, which
// accounts, and connecting the hook. It stands in for the Sessions view until
// finished; terminal tabs (an account's sign-in) still work meanwhile.
export function Setup({ step, onStep, onDone }: { step: number; onStep: (n: number) => void; onDone: () => void }) {
  const [state, setState] = useState<SetupState | null>(null);
  const [error, setError] = useState("");
  // Daily use starts from the tray, so this is on unless unticked.
  const [startWithWindows, setStartWithWindows] = useState(true);
  const load = () => api.setupState().then(setState, (e) => setError(String(e)));
  useEffect(() => { load(); }, []);
  if (!state) return <div className="screen">{error ? <p className="error">{error}</p> : <p className="meta">Loading…</p>}</div>;

  const chosen = !!state.data_dir;
  const go = (n: number) => { setError(""); onStep(n); };
  const finish = async () => {
    try {
      if (onWindows) await api.setAutostart(startWithWindows);
      await api.finishSetup();
      onDone();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="screen setup">
      <h1>Set up Ezzio</h1>
      <nav className="setup-steps" aria-label="Setup steps">
        {STEPS.map((label, i) => (
          <button key={label} className={i === step ? "setup-step on" : "setup-step"} aria-current={i === step ? "step" : undefined}
            disabled={i > 0 && !chosen} onClick={() => go(i)}>{i + 1} · {label}</button>
        ))}
      </nav>
      {step === 0 && <Storage state={state} onChosen={() => { load(); go(1); }} />}
      {step === 1 && <Sources state={state} onChanged={load} />}
      {step === 2 && <Accounts />}
      {step === 3 && <section className="screen-section"><h2>Connect to Claude Code</h2><ConnectIntro /><ConnectList /></section>}
      {step === 3 && onWindows && (
        <label className="row">
          <input type="checkbox" checked={startWithWindows} onChange={(e) => setStartWithWindows(e.target.checked)} />
          Start Ezzio when Windows starts (it opens in the tray)
        </label>
      )}
      {error && <p className="error" role="alert">{error}</p>}
      {step > 0 && (
        <div className="actions">
          <button className="btn" onClick={() => go(step - 1)}>Back</button>
          {step < STEPS.length - 1
            ? <button className="btn primary" onClick={() => go(step + 1)}>Next</button>
            : <button className="btn primary" onClick={finish}>Finish</button>}
        </div>
      )}
    </div>
  );
}

function Storage({ state, onChosen }: { state: SetupState; onChosen: () => void }) {
  const [folder, setFolder] = useState(state.data_dir ?? state.suggested);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const pickData = async () => {
    const p = await browse("Choose a folder for Ezzio's data", folder).catch((e) => { setError(String(e)); return null; });
    if (p) { setFolder(p); setError(""); }
  };
  const choose = async () => {
    setBusy(true);
    try {
      await api.chooseDataDir(folder);
      onChosen();
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  return (
    <section className="screen-section">
      <h2>Where should Ezzio keep its data?</h2>
      <p className="meta">
        Saved pictures, transcripts kept past Claude Code's cleanup, and the search index. This grows over time, so a roomy drive is best.
        Your Claude Code files are only read, never moved.
      </p>
      {state.data_dir ? (
        <p className="notice">Ezzio keeps its data in <span className="mono">{state.data_dir}</span>. Moving it comes in a later version.</p>
      ) : (
        <>
          {state.drives.length > 1 && (
            <div className="row-line wrap">
              {state.drives.map((d) => (
                <button key={d.root} className={folder.toUpperCase().startsWith(d.root.toUpperCase()) ? "acct on" : "acct"}
                  onClick={() => setFolder(state.suggested.toUpperCase().startsWith(d.root.toUpperCase()) ? state.suggested : `${d.root}Ezzio`)}>
                  <span className="mono">{d.root}</span> <span className="meta">{gb(d.free)}</span>
                </button>
              ))}
            </div>
          )}
          <label className="row-line">
            <span className="meta">Folder</span>
            {/* Clicking the path opens Windows' folder picker. */}
            <input className="field grow-field clickable" aria-label="Data folder (click to choose)" title="Click to choose a folder" readOnly value={folder}
              onClick={pickData} onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); pickData(); } }} />
            <button className="btn" onClick={pickData}>Browse…</button>
          </label>
          {error && <span className="error" role="alert">{error}</span>}
          <div className="actions">
            <button className="btn primary" disabled={busy || !folder.trim()} onClick={choose}>Use this folder</button>
          </div>
        </>
      )}
      {state.data_dir && <div className="actions"><button className="btn primary" onClick={onChosen}>Next</button></div>}
    </section>
  );
}

function Sources({ state, onChanged }: { state: SetupState; onChanged: () => void }) {
  const [dirs, setDirs] = useState<ConfigDirInfo[] | null>(null);
  const [adding, setAdding] = useState("");
  const [error, setError] = useState("");
  const [looking, setLooking] = useState(false);
  const loadDirs = () => api.configDirs().then(setDirs, () => setDirs([]));
  useEffect(() => {
    loadDirs();
    const sub = onDirsReady(loadDirs);
    return () => { sub.then((off) => off()); };
  }, []);
  const lookAgain = async () => {
    setLooking(true);
    await api.rediscover().catch((e) => setError(String(e)));
    setLooking(false);
  };
  const add = async () => {
    try {
      await api.addSourceFolder(adding);
      setAdding("");
      setError("");
      onChanged();
    } catch (e) {
      setError(String(e));
    }
  };
  return (
    <section className="screen-section">
      <h2>Where does Claude Code run?</h2>
      <p className="meta">Ezzio looked for Claude Code folders in WSL and in your Windows profile.</p>
      {dirs === null && <p className="meta">Looking…</p>}
      {dirs?.length === 0 && (
        <p className="notice">
          No Claude Code folders found yet. Install Claude Code (in WSL or Windows), run <span className="mono">claude</span> once and sign in, then click Look again.
        </p>
      )}
      {dirs?.map((d) => (
        <div key={d.path} className="card">
          <div className="row-line">
            <span className="title">{d.label}</span>
            {state.extra_folders.includes(d.path) && (
              <button className="icon-mini" aria-label={`Stop using ${d.path}`}
                onClick={() => api.removeSourceFolder(d.path).then(onChanged, (e) => setError(String(e)))}>×</button>
            )}
          </div>
          <span className="meta mono">{d.path}</span>
        </div>
      ))}
      <div className="row-line">
        <input className="field grow-field" placeholder="Add another folder… (e.g. \\wsl.localhost\Ubuntu\home\you\.claude-other)" value={adding}
          onChange={(e) => { setAdding(e.target.value); setError(""); }} onKeyDown={(e) => { if (e.key === "Enter" && adding.trim()) add(); }} />
        <button className="btn" onClick={async () => {
          const p = await browse("Choose a Claude Code folder", adding).catch((e) => { setError(String(e)); return null; });
          if (p) { setAdding(p); setError(""); }
        }}>Browse…</button>
        <button className="btn" disabled={!adding.trim()} onClick={add}>Add</button>
        <button className="btn" disabled={looking} onClick={lookAgain}>{looking ? "Looking…" : "Look again"}</button>
      </div>
      {error && <span className="error" role="alert">{error}</span>}
    </section>
  );
}

function Accounts() {
  const { accounts } = useAccounts();
  const term = useTerm();
  const signedIn = accounts.filter((a) => a.login_dir);
  return (
    <section className="screen-section">
      <h2>Your Claude accounts</h2>
      <p className="meta">
        One account is all you need. Add more if you switch between them. Sign-in happens in Claude Code's own browser login; Ezzio never sees your password.
      </p>
      {signedIn.length === 0 && (
        <p className="notice">
          No account is signed in yet. Run <span className="mono">claude</span> in a terminal and sign in, then click Look again on the Sources step.
        </p>
      )}
      {signedIn.length > 0 && <AccountsSettings />}
      {signedIn.length > 0 && (
        <div className="actions">
          <button className="btn" onClick={term.addAccount}>+ Add account</button>
        </div>
      )}
      {signedIn.length > 0 && <span className="meta">Adding one gives it its own Claude Code folder and opens its sign-in in an Ezzio tab.</span>}
    </section>
  );
}
