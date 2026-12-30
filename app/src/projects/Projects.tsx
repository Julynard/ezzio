import { useEffect, useMemo, useState } from "react";
import { api, onProjectsChanged, type ConnectAsk, type GitAccount, type Project, type ProjectList } from "../api";
import { useAccounts } from "../accounts/context";
import { projectSessionDir } from "../accounts/model";
import { Dialog } from "../files/Dialogs";
import { useTerm } from "../term/context";
import { act } from "../ui/notify";
import { ConnectCard, ConnectDialog } from "./Connect";
import { PiecesDialog } from "./Pieces";
import { AI_CHECKS, HEADINGS, HOSTS, HOST_LABEL, accountText, aiText, filterProjects, hostCounts, hostOf, shortPath, statusText, type HostFilter } from "./model";

const LETTER: Record<HostFilter, string> = { all: "", github: "G", gitlab: "L", bitbucket: "B", other: "O", none: "–" };
const keyOf = (p: Project) => `${p.place}\n${p.path}`;

// The Projects tab (mockup Projects.dc.html): every folder where Claude Code
// ran, with its git host, account, status and AI setup.
export function Projects({ query }: { query: string }) {
  const [data, setData] = useState<ProjectList | null>(null);
  const [error, setError] = useState("");
  const [host, setHost] = useState<HostFilter>("all");
  const [sel, setSel] = useState<string | null>(null);
  const [connect, setConnect] = useState<ConnectAsk | null>(null);
  useEffect(() => {
    let live = true;
    const load = () => api.listProjects().then((l) => { if (live) { setData(l); setError(""); } }, (e) => live && setError(String(e)));
    load();
    api.refreshProjects().catch(() => {});
    const sub = onProjectsChanged(load);
    return () => { live = false; sub.then((off) => off()); };
  }, []);

  const all = data?.projects ?? [];
  const counts = useMemo(() => hostCounts(all), [all]);
  const rows = useMemo(() => filterProjects(all, host, query), [all, host, query]);
  const current = rows.find((p) => keyOf(p) === sel) ?? rows[0] ?? null;

  return (
    <div className="panes">
      <aside className="sidebar">
        <nav className="side-section" aria-label="Host filters">
          {HOSTS.filter(([k]) => k !== "other" || counts.other > 0).map(([k, label]) => (
            <button key={k} className={host === k ? "side-item on" : "side-item"} onClick={() => setHost(k)}>
              <span>{label}</span><span className="count">{counts[k]}</span>
            </button>
          ))}
        </nav>
        <Accounts accounts={data?.accounts ?? []} />
      </aside>
      <main className="listpane">
        <div className="listhead">
          <h1>{HEADINGS[host]}</h1>
          <span className="meta">{data?.busy ? "Reading git…" : "Folders where you've run Claude Code"}</span>
        </div>
        <div className="skillrows">
          {error && <p className="notice" role="alert">{error}</p>}
          {data?.notes.map((n) => <p key={n} className="notice">{n}</p>)}
          {!data && !error && <p className="meta">Reading projects…</p>}
          {data && rows.length === 0 && <p className="empty">{query.trim() ? `No project matches “${query.trim()}”.` : "Folders where you run Claude Code show up here. Start a session with + New session in Sessions."}</p>}
          {rows.length > 0 && (
            <div className="skillbox">
              <table className="projtable">
                <thead><tr><th scope="col">Project</th><th scope="col">Remote · account</th><th scope="col">Branch · status</th><th scope="col">AI setup</th></tr></thead>
                <tbody>
                  {rows.map((p) => {
                    const h = hostOf(p);
                    return (
                      <tr key={keyOf(p)} className={p === current ? "sel" : undefined} onClick={() => setSel(keyOf(p))}>
                        <td><div className="stack"><span className="projname">{p.name}{p.made && <span className="madetag">Made by Ezzio</span>}</span><span className="mono meta small">{shortPath(p.path)}</span></div></td>
                        <td><div className="row-line"><span className={`hostbadge h-${h}`}>{LETTER[h]}</span><span className="stack"><span>{p.remote ? HOST_LABEL[p.remote.kind] : "Not connected"}</span><span className={`small ${p.label ?? "meta"}`}>{accountText(p)}</span></span></div></td>
                        <td><div className="stack"><span className="mono branch">{p.branch ?? "—"}</span><span className="small soft">{statusText(p)}</span></div></td>
                        <td className="small soft">{aiText(p)}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </main>
      {connect && <ConnectDialog ask={connect} onClose={() => setConnect(null)} />}
      {current ? <ProjectDetail key={keyOf(current)} p={current} onConnect={setConnect} /> : <section className="detail" />}
    </div>
  );
}

function Accounts({ accounts }: { accounts: GitAccount[] }) {
  const [open, setOpen] = useState<string | null>(null);
  const [help, setHelp] = useState(false);
  const pick = async (a: GitAccount, label: "personal" | "work" | null) => {
    setOpen(null);
    await act(() => api.setGitLabel(a.key, label), label ? `Marked ${a.name} as ${label === "work" ? "Work" : "Personal"}` : `Cleared the label of ${a.name}`);
  };
  return (
    <section className="side-section" aria-label="Git accounts found">
      <div className="row-line spread"><span className="cap">Git accounts found</span><button className="icon-mini" aria-label="Add git account" onClick={() => setHelp(true)}>+</button></div>
      {accounts.length === 0 && <span className="meta">None found yet.</span>}
      {accounts.map((a) => (
        <div key={a.key} className="acctcard">
          <button className="acctbtn" aria-expanded={open === a.key} onClick={() => setOpen(open === a.key ? null : a.key)}
            title="Click to mark it Personal or Work">
            <span><b className={a.label ?? "meta"}>{HOST_LABEL[a.kind]}</b> · {a.name}</span>
            <span className="mono meta tiny">{a.via}</span>
          </button>
          {open === a.key && (
            <div className="row-line labelpick">
              <button className={a.label === "personal" ? "btn small on" : "btn small"} onClick={() => pick(a, "personal")}>Personal</button>
              <button className={a.label === "work" ? "btn small on" : "btn small"} onClick={() => pick(a, "work")}>Work</button>
              <button className="btn small" onClick={() => pick(a, null)}>Not set</button>
            </div>
          )}
        </div>
      ))}
      <span className="meta small para">Read from ~/.ssh/config, gh / glab logins and each repo's remote. You choose which are Personal and which are Work.</span>
      {help && (
        <Dialog label="Add a git account" onClose={() => setHelp(false)}>
          <h2>Add a git account</h2>
          <span className="para">Ezzio finds git accounts on its own; it doesn't sign in for you. Add one either way, then open this tab again:</span>
          <span className="para"><b>An SSH key per account:</b> add a <span className="mono">Host</span> alias to <span className="mono">~/.ssh/config</span>, for example <span className="mono">Host github-work</span> with <span className="mono">HostName github.com</span> and its <span className="mono">IdentityFile</span>, and use that alias in the repo's remote.</span>
          <span className="para"><b>A GitHub login:</b> run <span className="mono">gh auth login</span> in a terminal.</span>
          <div className="actions"><button className="btn primary" onClick={() => setHelp(false)}>OK</button></div>
        </Dialog>
      )}
    </section>
  );
}

function ProjectDetail({ p, onConnect }: { p: Project; onConnect: (a: ConnectAsk) => void }) {
  const term = useTerm();
  const { accounts } = useAccounts();
  const [ask, setAsk] = useState(false);
  const [fetching, setFetching] = useState(false);
  const [pieces, setPieces] = useState(false);
  const wantWork = p.mismatch === "work-personal";

  const newSession = async (prompt?: string) => {
    const org = await api.accountForFolder(p.path).catch(() => null);
    term.open({ kind: "New", config_dir: projectSessionDir(accounts, org, p.config_dir), cwd: p.path, ...(prompt ? { prompt } : {}) });
  };
  const fetch = async () => {
    setFetching(true);
    await act(() => api.fetchProject(p.place, p.path), `Fetched ${p.name}`);
    setFetching(false);
  };
  const emailKind = p.email == null ? "not set" : p.email_personal ? "personal email" : "work email";

  return (
    <section className="detail" aria-label="Project detail">
      <h2>{p.name}{p.made && <span className="madetag">Made by Ezzio</span>}</h2>
      <span className="mono meta">{shortPath(p.path)}</span>

      {p.remote || p.url ? (
        <>
          <div className="card">
            <span className="cap">Remote</span>
            <span className="mono link-text">{p.url}</span>
            {p.remote && <span className="para soft">{p.remote.how}</span>}
            <dl className="skillfacts">
              <dt>Branch</dt><dd className="mono branch">{p.branch ?? "—"}</dd>
              <dt>Status</dt><dd>{statusText(p)}</dd>
              <dt>Open PRs</dt><dd>{p.prs != null ? `${p.prs} open` : p.prs_note ?? "unknown"}</dd>
              <dt>Commits as</dt><dd title={p.email ?? undefined}>{emailKind}</dd>
            </dl>
          </div>
          {p.mismatch && (
            <div className="warncard">
              {wantWork ? "This Work repo commits with your personal email. Set a work email for this repo?" : "This Personal repo commits with your work email. Set a personal email for this repo?"}
              <div className="row-line">
                <button className="btn small" onClick={() => setAsk(true)}>{wantWork ? "Use work email here" : "Use personal email here"}</button>
                <button className="btn small" onClick={() => act(() => api.emailIsFine(p.path), "Won't warn about this repo again")}>It's fine</button>
              </div>
            </div>
          )}
          <div className="actions">
            <button className="btn primary" onClick={() => newSession()}>New Claude session here</button>
            {p.remote?.web_url && <button className="btn" onClick={() => act(() => api.openLink(p.remote!.web_url!), "Opening in your browser")}>Open on {HOST_LABEL[p.remote.kind]}</button>}
            <button className="btn" disabled={fetching} onClick={fetch}>{fetching ? "Fetching…" : "Fetch"}</button>
          </div>
        </>
      ) : (
        <>
          {p.exists ? <ConnectCard p={p} onAsk={onConnect} /> : (
            <div className="card"><span className="strong">Not connected to a remote</span><span className="soft small">{statusText(p)}</span></div>
          )}
          {p.exists && <div className="actions"><button className="btn primary" onClick={() => newSession()}>New Claude session here</button></div>}
        </>
      )}

      <div className="card">
        <span className="cap">AI-ready structure</span>
        {AI_CHECKS.map((c, i) => <span key={c}>{p.ai[i] ? "✓" : "○"} {c}</span>)}
        <span className="meta small">Verify skill and .audit/ decision logs follow Lauren Tan's pstack.</span>
        <button className="btn start" disabled={!p.exists || !p.probed || p.ai.every(Boolean)} onClick={() => setPieces(true)}>Add missing pieces (preview first)</button>
      </div>
      {ask && <EmailDialog p={p} onClose={() => setAsk(false)} />}
      {pieces && <PiecesDialog p={p} onClose={() => setPieces(false)} onSession={(prompt) => newSession(prompt)} />}
    </section>
  );
}

function EmailDialog({ p, onClose }: { p: Project; onClose: () => void }) {
  const [email, setEmail] = useState(p.suggest_email ?? "");
  const kind = p.mismatch === "work-personal" ? "work" : "personal";
  const save = async () => {
    if (await act(() => api.setRepoEmail(p.place, p.path, email), `${p.name} now commits as ${email.trim()}`)) onClose();
  };
  return (
    <Dialog label={`Set a ${kind} email for this repo`} onClose={onClose}>
      <h2>Set a {kind} email for {p.name}</h2>
      <span className="meta">Only this repo changes. Earlier commits keep their email.</span>
      <input className="field" aria-label="Email" placeholder={`your ${kind} email`} value={email} onChange={(e) => setEmail(e.target.value)} autoFocus
        onKeyDown={(e) => { if (e.key === "Enter" && email.trim()) save(); }} />
      <span className="meta">Ezzio runs, in <span className="mono">{shortPath(p.path)}</span>:</span>
      <pre className="mono cmdline">git config user.email {email.trim() || "…"}</pre>
      <div className="actions">
        <button className="btn" onClick={onClose}>Cancel</button>
        <button className="btn primary" disabled={!email.trim()} onClick={save}>Set email</button>
      </div>
    </Dialog>
  );
}
