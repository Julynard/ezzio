import { useEffect, useMemo, useState } from "react";
import { api, onProjectsChanged, type ConfigDirInfo, type FolderRule, type Project } from "../api";
import type { TabTarget } from "./tabs";
import { ink } from "../theme/store";
import { useAccounts } from "../accounts/context";
import { Dropdown } from "../ui/Dropdown";
import { newSessionDir, projectSessionDir } from "../accounts/model";
import { shortPath } from "../projects/model";
import { defaultParent, homeOf, isTypedPath, pickProjects } from "./folderPick";

const DEFAULT_NAME = "ezzio-project";

export function NewSession({ onStart, onCancel }: { onStart: (t: TabTarget) => void; onCancel: () => void }) {
  const [dirs, setDirs] = useState<ConfigDirInfo[]>([]);
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [rules, setRules] = useState<FolderRule[]>([]);
  const { accounts } = useAccounts();
  const [mode, setMode] = useState<"existing" | "new">("existing");
  const [dir, setDir] = useState("");
  const [query, setQuery] = useState("");
  const [name, setName] = useState(DEFAULT_NAME);
  const [parent, setParent] = useState<string | null>(null);
  // The preview names the inputs it was made for, so Enter never creates a
  // folder other than the one on screen.
  const [preview, setPreview] = useState<{ path: string | null; error: string; for: string }>({ path: null, error: "", for: "" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  // An account picked by hand always wins over a folder rule.
  const [picked, setPicked] = useState(false);
  const [byRule, setByRule] = useState(false);
  useEffect(() => {
    api.configDirs().then(setDirs);
    api.listFolderRules().then(setRules, () => {});
    // Git facts merge folders of one repo and drop missing ones: ask for them
    // and take the list again as they come in.
    const load = () => api.listProjects().then((l) => setProjects(l.projects.filter((p) => p.exists)), () => setProjects((p) => p ?? []));
    load();
    api.refreshProjects().catch(() => {});
    const sub = onProjectsChanged(load);
    return () => { sub.then((off) => off()); };
  }, []);
  const [ruleOrgs, setRuleOrgs] = useState<Record<string, string | null>>({});
  useEffect(() => {
    let live = true;
    Promise.all((projects ?? []).map(async (p) => [p.path, await api.accountForFolder(p.path).catch(() => null)] as const))
      .then((l) => { if (live) setRuleOrgs(Object.fromEntries(l)); });
    return () => { live = false; };
  }, [projects]);
  const ruleDir = (org: string | null) => (org ? accounts.find((a) => a.org === org)?.login_dir ?? null : null);
  const typed = mode === "existing" && isTypedPath(query) ? query.trim() : "";
  // Until an account is picked by hand: the folder rule's account for a typed
  // folder, else the default.
  useEffect(() => {
    if (picked) return;
    let live = true;
    (typed ? api.accountForFolder(typed) : Promise.resolve(null)).then((org) => {
      if (!live) return;
      const d = ruleDir(org);
      setByRule(!!d);
      setDir(d || newSessionDir(accounts, null) || dirs[0]?.path || "");
    }, () => {});
    return () => { live = false; };
  }, [typed, picked, accounts, dirs]);

  // A new folder goes in the account's folder rule (Work: ~/repos), else
  // where most of its projects are, never in another account's rule folder.
  // Until edited.
  const account = accounts.find((a) => a.login_dir === dir || a.extra_dirs.includes(dir));
  const accountDirs = account ? [account.login_dir, ...account.extra_dirs].filter(Boolean) as string[] : [dir];
  const own = rules.filter((r) => account && r.org === account.org).map((r) => r.folder);
  const others = rules.filter((r) => !account || r.org !== account.org).map((r) => r.folder);
  const suggested = useMemo(() => (dir && projects ? defaultParent(projects.filter((p) => accountDirs.includes(p.config_dir)).map((p) => p.path), homeOf(dir), own, others) : ""),
    [dir, projects, accountDirs.join("\n"), own.join("\n"), others.join("\n")]);
  const where = parent ?? suggested;
  useEffect(() => {
    const key = `${dir}\n${where}\n${name}`;
    if (mode !== "new" || !dir || !where.trim() || !name.trim()) { setPreview({ path: null, error: "", for: key }); return; }
    let live = true;
    const t = setTimeout(() => api.projectFolderPreview(dir, where, name).then(
      (path) => live && setPreview({ path, error: "", for: key }), (e) => live && setPreview({ path: null, error: String(e), for: key })), 200);
    return () => { live = false; clearTimeout(t); };
  }, [mode, dir, where, name]);

  const list = useMemo(() => pickProjects(projects ?? [], typed ? "" : query), [projects, query, typed]);
  const start = (configDir: string, folder: string) => onStart({ kind: "New", config_dir: configDir, cwd: folder.trim() || null });
  const startProject = async (p: Project) => {
    if (picked) { start(dir, p.path); return; }
    const org = await api.accountForFolder(p.path).catch(() => null);
    start(projectSessionDir(accounts, org, p.config_dir), p.path);
  };
  // Named on the project when it isn't the account shown below the list.
  const otherAccount = (p: Project) => {
    if (picked || !(p.path in ruleOrgs)) return null;
    const d = projectSessionDir(accounts, ruleOrgs[p.path], p.config_dir);
    if (d === dir) return null;
    const a = accounts.find((x) => x.login_dir === d || x.extra_dirs.includes(d));
    return a ? { name: a.name, color: a.color } : { name: dirs.find((x) => x.path === d)?.label ?? d, color: undefined };
  };
  const create = async () => {
    setBusy(true);
    setError("");
    try {
      const path = await api.createProjectFolder(dir, where, name);
      start(dir, path);
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };
  const go = () => {
    if (mode === "new") { if (preview.path && current) create(); return; }
    if (typed) start(dir, typed);
    else if (list[0]) startProject(list[0]);
  };
  const current = preview.for === `${dir}\n${where}\n${name}`;
  const canGo = !!dir && !busy && (mode === "new" ? !!preview.path && current : !!typed || list.length > 0);
  const keys = (e: React.KeyboardEvent) => { if (e.key === "Enter" && canGo) go(); if (e.key === "Escape") onCancel(); };

  return (
    <div className="modal-back" onClick={onCancel}>
      <div className="card modal" role="dialog" aria-label="New session" onClick={(e) => e.stopPropagation()}>
        <h2>New session</h2>
        <div className="seg" role="tablist" aria-label="Project">
          <button role="tab" aria-selected={mode === "existing"} className={mode === "existing" ? "on" : ""} onClick={() => setMode("existing")}>Existing project</button>
          <button role="tab" aria-selected={mode === "new"} className={mode === "new" ? "on" : ""} onClick={() => setMode("new")}>New project</button>
        </div>
        {mode === "existing" ? (
          <>
            <input className="field" autoFocus aria-label="Search projects or type a folder" placeholder="Search projects, or type a folder path"
              value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={keys} />
            <div className="picklist">
              {typed && <button className="side-item" onClick={() => start(dir, typed)}><span>Start in <span className="mono">{typed}</span></span></button>}
              {!typed && projects === null && <span className="meta">Reading projects…</span>}
              {!typed && projects && list.length === 0 && (query.trim()
                ? <span className="meta">No project matches. Type a folder path to use any folder.</span>
                : <>
                    <button className="side-item" disabled={!dir} onClick={() => start(dir, "")}><span>Start in your home folder</span></button>
                    <span className="meta">No projects yet. You can also type a folder path above.</span>
                  </>)}
              {!typed && list.map((p) => {
                const other = otherAccount(p);
                return (
                  <button key={`${p.place}\n${p.path}`} className="side-item pick" onClick={() => startProject(p)}>
                    <span className="pickname">{p.name}{p.made && <span className="madetag">Made by Ezzio</span>}{other && <span className="meta">uses <span style={{ color: other.color && ink(other.color) }}>{other.name}</span></span>}</span>
                    <span className="mono meta">{shortPath(p.path)}</span>
                  </button>
                );
              })}
            </div>
          </>
        ) : (
          <>
            <label className="fieldrow"><span className="meta">Name</span>
              <input className="field mono" autoFocus aria-label="Folder name" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={keys} /></label>
            <label className="fieldrow"><span className="meta">Create in</span>
              <input className="field mono" aria-label="Create in" value={where} onChange={(e) => setParent(e.target.value)} onKeyDown={keys} /></label>
            {preview.path && <span className="meta">Creates <span className="mono">{preview.path}</span>, marked as made by Ezzio.</span>}
            {preview.error && <span className="meta warn">{preview.error}</span>}
          </>
        )}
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
        {error && <p className="notice" role="alert">{error}</p>}
        <div className="actions">
          <button className="btn" onClick={onCancel}>Cancel</button>
          <button className="btn primary" disabled={!canGo} onClick={go}>{mode === "new" ? (busy ? "Creating…" : "Create and start") : "Start"}</button>
        </div>
      </div>
    </div>
  );
}
