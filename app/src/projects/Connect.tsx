import { useEffect, useState } from "react";
import { api, type ConnectAsk, type ConnectPlan, type ConnectResult, type GitAccount, type Project } from "../api";
import { Dialog } from "../files/Dialogs";
import { Dropdown } from "../ui/Dropdown";
import { act } from "../ui/notify";
import { statusText } from "./model";

type Host = ConnectAsk["host"];
const HOSTS: [Host, string][] = [["github", "GitHub"], ["gitlab", "GitLab"], ["bitbucket", "Bitbucket"]];
const NEW_PAGE: Record<Host, string> = { github: "https://github.com/new", gitlab: "https://gitlab.com/projects/new", bitbucket: "https://bitbucket.org/repo/create" };
const PASTE = "paste";

// The not-connected card (mockup Projects.dc.html): put a folder on a git host.
export function ConnectCard({ p, accounts }: { p: Project; accounts: GitAccount[] }) {
  const [host, setHost] = useState<Host>("github");
  const ghUser = accounts.find((a) => a.key === "default:github.com" && a.via.includes("gh login"))?.name ?? null;
  const aliases = accounts.filter((a) => a.kind === "github" && a.key.startsWith("ssh:"));
  // GitHub with a gh login: create the repo; the choice is how the remote signs in.
  const ghChoices = ghUser ? [
    ...aliases.map((a) => ({ value: `ssh:${a.name}`, label: `GitHub · ${ghUser}`, hint: `ssh alias ${a.name}` })),
    { value: "ssh", label: `GitHub · ${ghUser}`, hint: "default SSH key" },
    { value: "https", label: `GitHub · ${ghUser}`, hint: "HTTPS through gh" },
  ] : [];
  const [via, setVia] = useState(ghChoices[0]?.value ?? PASTE);
  const [name, setName] = useState(p.name);
  const [url, setUrl] = useState("");
  const [priv, setPriv] = useState(true);
  const [ask, setAsk] = useState<ConnectAsk | null>(null);
  const create = host === "github" && via !== PASTE && ghChoices.length > 0;
  const go = () => setAsk({ place: p.place, path: p.path, host, url: create ? null : url.trim(), name: name.trim(), private: priv, via: create ? via : "" });
  const label = HOSTS.find(([h]) => h === host)![1];

  return (
    <div className="card">
      <span className="strong">Not connected to a remote</span>
      <span className="soft small">{statusText(p)}</span>
      <span className="cap">Connect to</span>
      <div className="hostpick">
        {HOSTS.map(([h, l]) => <button key={h} className={host === h ? "btn on" : "btn"} onClick={() => setHost(h)}>{l}</button>)}
      </div>
      {host === "github" && (
        <label className="fieldrow"><span className="meta">Account</span>
          <Dropdown field label="Account" value={create ? via : PASTE} onChange={setVia}
            options={[...ghChoices, { value: PASTE, label: "Paste an address instead", hint: ghUser ? undefined : "gh isn't signed in" }]} /></label>
      )}
      {create ? (
        <>
          <label className="fieldrow"><span className="meta">Repository name</span>
            <input className="field mono" aria-label="Repository name" value={name} onChange={(e) => setName(e.target.value)} /></label>
          <div className="row-line soft small" role="radiogroup" aria-label="Visibility">
            <label><input type="radio" name="vis" checked={priv} onChange={() => setPriv(true)} /> Private</label>
            <label><input type="radio" name="vis" checked={!priv} onChange={() => setPriv(false)} /> Public</label>
          </div>
        </>
      ) : (
        <>
          <span className="meta small">Create the repository on {label}, then paste its address here. <button className="linkish" onClick={() => act(() => api.openLink(NEW_PAGE[host]), "Opening in your browser")}>Open {label}</button></span>
          <label className="fieldrow"><span className="meta">Repository address</span>
            <input className="field mono" aria-label="Repository address" placeholder={host === "github" ? "git@github.com:you/name.git" : host === "gitlab" ? "git@gitlab.com:you/name.git" : "git@bitbucket.org:you/name.git"}
              value={url} onChange={(e) => setUrl(e.target.value)} /></label>
        </>
      )}
      <button className="btn primary" disabled={create ? !name.trim() : !url.trim()} onClick={go}>{create ? "Create repository and push" : "Connect and push"}</button>
      <span className="meta small">Runs git init if needed, {create ? "creates the repo with the chosen account, " : ""}adds the remote and pushes. Shows each step before it runs.</span>
      {ask && <ConnectDialog ask={ask} onClose={() => setAsk(null)} />}
    </div>
  );
}

function ConnectDialog({ ask, onClose }: { ask: ConnectAsk; onClose: () => void }) {
  const [plan, setPlan] = useState<ConnectPlan | null>(null);
  const [error, setError] = useState("");
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<ConnectResult | null>(null);
  useEffect(() => { api.projectConnectPreview(ask).then(setPlan, (e) => setError(String(e))); }, [ask]);
  const runIt = async () => {
    setRunning(true);
    try { setResult(await api.projectConnectRun(ask)); } catch (e) { setError(String(e)); }
    setRunning(false);
  };
  const mark = (step: string) => (result?.done.includes(step) ? "✓" : result?.failed?.[0] === step ? "✗" : result ? "–" : "•");
  return (
    <Dialog label="Connect to a remote" onClose={running ? () => {} : onClose}>
      <h2>{result ? (result.failed ? "Stopped at a step" : "Connected") : "These steps will run"}</h2>
      {error && <p className="notice" role="alert">{error}</p>}
      {!plan && !error && <span className="meta">Working out the steps…</span>}
      {plan && (
        <>
          <ol className="steplist">
            {plan.steps.map((s) => <li key={s}><span className="stepmark">{mark(s)}</span><span className="mono">{s}</span></li>)}
          </ol>
          {result?.failed && <pre className="mono cmdline">{result.failed[1] || "No message."}</pre>}
          {result?.failed && result.done.length > 0 && <span className="meta">The steps marked ✓ are done. Fix the problem, then finish the rest in a terminal.</span>}
          {plan.file_count > 0 && !result && (
            <details className="filelist"><summary>The first commit holds {plan.file_count} file{plan.file_count === 1 ? "" : "s"}</summary>
              {plan.files.map((f) => <span key={f} className="mono small">{f}</span>)}
              {plan.file_count > plan.files.length && <span className="meta">and {plan.file_count - plan.files.length} more</span>}
            </details>
          )}
          {plan.blocked && <p className="warncard">{plan.blocked}</p>}
        </>
      )}
      <div className="actions">
        {result ? <button className="btn primary" onClick={onClose}>Close</button> : (
          <>
            <button className="btn" disabled={running} onClick={onClose}>Cancel</button>
            <button className="btn primary" disabled={!plan || !!plan.blocked || running} onClick={runIt}>{running ? "Running…" : "Run these steps"}</button>
          </>
        )}
      </div>
    </Dialog>
  );
}
