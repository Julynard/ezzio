import { useEffect, useState } from "react";
import { api, onPtyExit } from "../api";
import { useTerm } from "../term/context";
import type { Tool } from "../term/tabs";
import { toggle as toggleIn } from "../transfer/model";
import { canInstall, missing, nextStep, TOOL_NAMES, type Machine } from "./model";

// Settings › This computer, and the Sources step of first-run setup: what
// Claude Code needs in WSL, and installing the latest of what is missing.
export function MachineSetup() {
  const term = useTerm();
  const [m, setM] = useState<Machine | null>(null);
  const [picked, setPicked] = useState<Set<Tool>>(new Set());
  const [busy, setBusy] = useState(true);
  const [note, setNote] = useState("");
  const [error, setError] = useState("");

  const check = async (look: boolean) => {
    setBusy(true);
    try {
      const next = await api.checkMachine(look);
      setM(next);
      setPicked(new Set(missing(next)));
      setError("");
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  useEffect(() => {
    check(false);
    // An install or a sign-in that ended may have changed the answer.
    const sub = onPtyExit(() => check(true));
    return () => { sub.then((off) => off()); };
  }, []);

  const installWsl = async () => {
    setBusy(true);
    setError("");
    try {
      await api.installWsl();
      setNote("Windows is installing WSL in its own window. When it's done, restart the computer if it asks, open Ubuntu from the Start menu and make your Linux user. Then come back and check again.");
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };

  if (m && nextStep(m) === "nothing") return null;
  const step = m && nextStep(m);
  const command = (t: Tool) => m?.commands.find(([n]) => n === t)?.[1] ?? "";
  const blocked = m && canInstall(m, picked);
  return (
    <section className="screen-section">
      <h2>This computer</h2>
      {!m && busy && <p className="meta" role="status">Checking what's installed… This can take a moment while WSL starts.</p>}
      {m && step && (
        <div className="card">
          <Row name="WSL" value={m.distro ?? (m.unsure ? "couldn't check" : "not installed")} ok={!!m.distro} />
          {m.found && (["basics", "claude", "node"] as Tool[]).map((t) => {
            const v = m.found![t];
            return <Row key={t} name={TOOL_NAMES[t]} value={v === true ? "installed" : v || (t === "node" ? "not installed. Only some hooks and plugins need it" : "not installed")} ok={!!v} />;
          })}
          {step === "unsure" && <p className="meta">WSL didn't answer, so Ezzio can't tell what is installed. It may still be starting: check again in a moment.</p>}
          {step === "wsl" && (
            <>
              <p className="meta">Ezzio sets Claude Code up in WSL, Microsoft's Linux for Windows. Windows asks for your permission first, and you may have to restart. This is the command:</p>
              <div className="diff one"><pre>{m.wsl_command}</pre></div>
              <p className="meta">Rather have Claude Code on Windows itself? Install it from claude.ai, run it once, then check again.</p>
              <div className="row"><button className="btn primary" disabled={busy} onClick={installWsl}>Install WSL…</button></div>
            </>
          )}
          {step === "user" && <p className="meta">{m.distro} is installed, but it has no Linux user yet. Open {m.distro} from the Start menu, pick a user name and password, then check again.</p>}
          {step === "tools" && (
            <>
              <p className="meta">Ezzio can get the latest version of what's missing. These commands run in a tab, one after the other. Linux may ask for your password.</p>
              {missing(m).map((t) => (
                <div key={t}>
                  <label className="row"><input type="checkbox" checked={picked.has(t)} onChange={() => setPicked((p) => toggleIn(p, t))} />{TOOL_NAMES[t]}</label>
                  <div className="diff one"><pre className="wrap">{command(t)}</pre></div>
                </div>
              ))}
              {blocked && <p className="meta">{blocked}</p>}
              <div className="row">
                <button className="btn primary" disabled={busy || !!blocked}
                  onClick={() => term.open({ kind: "Setup", job: { kind: "install", tools: [...picked] } })}>Install in a tab</button>
              </div>
            </>
          )}
          {m.found?.claude && !m.signed_in && (
            <>
              <p className="meta">Claude Code isn't signed in yet. This starts it in a tab: follow its steps, then type <span className="mono">/exit</span>. Ezzio never sees your password.</p>
              <div className="row"><button className="btn primary" disabled={busy} onClick={() => term.open({ kind: "Setup", job: { kind: "signin" } })}>Sign in in a tab</button></div>
            </>
          )}
          {step === "done" && <p className="ok">Ready.</p>}
        </div>
      )}
      {note && <p className="notice" role="status">{note}</p>}
      {error && <p className="notice" role="alert">{error}</p>}
      <div className="row"><button className="btn" disabled={busy} onClick={() => { setNote(""); check(true); }}>{busy ? "Checking…" : "Check again"}</button></div>
    </section>
  );
}

function Row({ name, value, ok }: { name: string; value: string; ok: boolean }) {
  return <div className="row-line"><span>{name}</span><span className={ok ? "meta mono" : "meta"}>{value}</span></div>;
}
