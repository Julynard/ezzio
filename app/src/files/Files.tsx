import { useEffect, useMemo, useState } from "react";
import { api, onFilesChanged, onIndexChanged, type Group, type SessionRow } from "../api";
import { useAccounts } from "../accounts/context";
import { GroupPicker } from "../hub/GroupPicker";
import { dateTime, WHEN, type When } from "../hub/model";
import { Dropdown } from "../ui/Dropdown";
import { photoUrl } from "./actions";
import { AttachDialog, CleanUpDialog, DeleteFilesDialog } from "./Dialogs";
import { FileDetail } from "./FileDetail";
import { Links } from "./Links";
import { Protected, useVault } from "./Protected";
import { byDate, fileExt, KIND_LABEL, KINDS, narrowFiles, NO_FILTERS, sizeText, type FileFilters, type FileRow, type Kind, type LinkRow, type SessionInfo } from "./model";

// Cards drawn at once; "Show more" adds another batch.
const BATCH = 90;

// Files, photos & links of every session (mockup Files.dc.html).
export function Files({ query, session }: { query: string; session: string | null }) {
  const { accounts } = useAccounts();
  const [files, setFiles] = useState<FileRow[] | null>(null);
  const [failed, setFailed] = useState("");
  const [links, setLinks] = useState<LinkRow[]>([]);
  const [rows, setRows] = useState<SessionRow[]>([]);
  const [groups, setGroups] = useState<Group[]>([]);
  const [readable, setReadable] = useState(true);
  const [kind, setKind] = useState<Kind>("all");
  const [filters, setFilters] = useState<FileFilters>({ ...NO_FILTERS, session });
  const [current, setCurrent] = useState<number | null>(null);
  const [ticked, setTicked] = useState<Set<number>>(new Set());
  const [limit, setLimit] = useState(BATCH);
  const [dialog, setDialog] = useState<{ kind: "attach" | "delete"; ids: number[] } | { kind: "clean" } | null>(null);
  const q = query.trim();
  const vault = useVault();

  const loadSessions = () => {
    api.listSessions().then(setRows, () => {});
    api.listGroups().then(setGroups, () => {});
  };
  useEffect(() => {
    loadSessions();
    api.canReadPhotos().then(setReadable, () => {});
    const sub = onIndexChanged(loadSessions);
    return () => { sub.then((off) => off()); };
  }, []);
  const load = () => Promise.all([api.listFiles(q), api.listLinks(q)]).then(([f, l]) => { setFiles(f); setLinks(l); setFailed(""); }, (e) => { setFiles([]); setFailed(String(e)); });
  useEffect(() => {
    const t = setTimeout(load, q ? 150 : 0);
    const sub = onFilesChanged(load);
    return () => { clearTimeout(t); sub.then((off) => off()); };
  }, [q]);
  useEffect(() => setLimit(BATCH), [q, kind, filters]);

  const sessions = useMemo(() => new Map<string, SessionInfo>(rows.map((s) => [s.id, { title: s.title, project: s.project, orgIds: s.org_ids, hidden: s.hidden, groupIds: s.group_ids }])), [rows]);
  const projects = useMemo(() => [...new Set(rows.map((r) => r.project))], [rows]);
  const inFilters = useMemo(() => narrowFiles(files ?? [], filters, sessions), [files, filters, sessions]);
  const shownLinks = useMemo(() => narrowFiles(links, filters, sessions), [links, filters, sessions]);
  const shown = useMemo(() => (kind === "all" ? inFilters : inFilters.filter((f) => f.kind === kind)), [inFilters, kind]);
  // Files filtered out of view are never changed.
  const picked = shown.filter((f) => ticked.has(f.id));
  const file = shown.find((f) => f.id === current) ?? shown[0] ?? null;
  const saved = (files ?? []).reduce((n, f) => n + f.size, 0);
  const number = (k: Kind) => (k === "all" ? inFilters.length : k === "links" ? shownLinks.length : k === "protected" ? vault?.count || "" : inFilters.filter((f) => f.kind === k).length);
  const tick = (ids: number[], on: boolean) => setTicked((t) => { const n = new Set(t); for (const id of ids) if (on) n.add(id); else n.delete(id); return n; });
  const done = () => { setTicked(new Set()); load(); loadSessions(); };
  const set = (f: Partial<FileFilters>) => setFilters({ ...filters, ...f });
  const active = filters.org !== null || filters.project !== null || filters.group !== null || filters.when !== "any" || filters.session !== null;
  const listed = (ids: number[]) => shown.filter((f) => ids.includes(f.id) && f.kind === "edited").length;

  return (
    <div className="panes filepanes">
      <aside className="sidebar">
        <nav className="kinds" aria-label="File types">
          {KINDS.map((k) => (
            <button key={k.id} className={kind === k.id ? "side-item on" : "side-item"} aria-current={kind === k.id ? "page" : undefined} onClick={() => setKind(k.id)}>
              <span>{k.label}</span><span className="count">{k.id === "protected" && vault && !vault.open && vault.has_pin ? <Lock /> : null}{files ? number(k.id) : ""}</span>
            </button>
          ))}
        </nav>
        <section className="side-section" aria-label="Storage">
          <div className="cap">Storage</div>
          {!q && files && <span className="meta">{sizeText(saved)} of saved photos, documents and pastes</span>}
          <div><button className="btn slim" onClick={() => setDialog({ kind: "clean" })}>Clean up older than…</button></div>
        </section>
        {!readable && <p className="meta para">Windows has no text recognition for your language, so text inside photos isn't searched.</p>}
      </aside>

      <main className="listpane">
        <div className="listhead">
          <h1>{q && kind !== "protected" ? `Results for “${q}”` : KINDS.find((k) => k.id === kind)!.label}</h1>
          {kind !== "protected" && <span className="meta">{kind === "links" ? `${shownLinks.length} links` : `${shown.length} ${shown.length === 1 ? "file" : "files"}`}</span>}
        </div>
        {kind === "protected" && <div className="filerows"><Protected status={vault} /></div>}
        {kind !== "protected" && <>
        <div className="listtools" role="group" aria-label="Filter files">
          {filters.session !== null && (
            <button className="dd on" aria-label="Stop showing only one session" onClick={() => set({ session: null })}><span className="clip">{sessions.get(filters.session)?.title ?? "One session"}</span><span aria-hidden="true">×</span></button>
          )}
          <Dropdown label="Account" value={filters.org ?? ""} active={filters.org !== null} onChange={(v) => set({ org: v || null })}
            options={[{ value: "", label: "All accounts" }, ...accounts.map((a) => ({ value: a.org, label: a.name, color: a.color }))]} />
          <Dropdown label="Project" value={filters.project ?? ""} active={filters.project !== null} onChange={(v) => set({ project: v || null })}
            options={[{ value: "", label: "All projects" }, ...projects.map((p) => ({ value: p, label: p }))]} />
          <Dropdown label="Group" value={String(filters.group ?? "")} active={filters.group !== null} onChange={(v) => set({ group: v ? Number(v) : null })}
            options={[{ value: "", label: "All groups" }, ...groups.map((g) => ({ value: String(g.id), label: g.name, color: g.color }))]} />
          <Dropdown label="Date" value={filters.when} active={filters.when !== "any"} onChange={(v) => set({ when: v as When })} options={WHEN.map((w) => ({ value: w.id, label: w.label }))} />
          {active && <button className="linkish" onClick={() => setFilters(NO_FILTERS)}>Clear</button>}
        </div>
        <div className="filerows">
          {!files && <p className="empty">Looking for files…</p>}
          {failed && <p className="empty" role="alert">Ezzio couldn't read your files: {failed} <button className="linkish inherit" onClick={() => load()}>Try again</button></p>}
          {kind === "links" && files && !failed && (shownLinks.length ? <Links rows={shownLinks} sessions={sessions} /> : <p className="empty">{q ? "No link matches." : "Links from your sessions show up here: ones you paste, ones Claude gives you, and pages it looks up."}</p>)}
          {kind !== "links" && files && !failed && shown.length === 0 && (
            <p className="empty">{q ? "No file matches." : "Screenshots, pastes and files from your sessions show up here."} {shownLinks.length > 0 && <button className="linkish inherit" onClick={() => setKind("links")}>{shownLinks.length} {shownLinks.length === 1 ? "link matches" : "links match"}</button>}</p>
          )}
          {kind !== "links" && byDate(shown.slice(0, limit)).map((g) => (
            <section key={g.label}>
              <h2 className="datehead filehead">{g.label}</h2>
              <div className="filegrid">
                {g.rows.map((f) => (
                  <div key={f.id} className={`filecard${f === file ? " sel" : ""}${ticked.has(f.id) ? " ticked" : ""}`}>
                    <label className="tick"><input type="checkbox" aria-label={`Select ${f.name}`} checked={ticked.has(f.id)} onChange={(e) => tick([f.id], e.target.checked)} /></label>
                    <button aria-pressed={f === file} onClick={() => setCurrent(f.id)}>
                      <span className={`thumb k-${f.kind}`}>{f.locked && !vault?.open ? <span className="lockthumb"><Lock /> Protected</span> : f.kind === "photo" ? <img src={photoUrl(f.id)} alt="" loading="lazy" decoding="async" /> : <><KindIcon kind={f.kind} ext={f.kind === "paste" ? "" : fileExt(f.name)} /><span>{KIND_LABEL[f.kind]}{f.kind === "edited" && <> · <span className="add">+{f.added}</span> <span className="del">−{f.removed}</span></>}</span></>}</span>
                      <b className="clip">{f.name}</b>
                      <span className="meta clip">{dateTime(f.at).split(",")[0]} · {sessions.get(f.session_id)?.title ?? "Deleted session"}</span>
                      {(f.why || f.message) && <span className="filewhy">{f.why ?? f.message}</span>}
                    </button>
                  </div>
                ))}
              </div>
            </section>
          ))}
          {kind !== "links" && shown.length > limit && <button className="btn center" onClick={() => setLimit(limit + BATCH)}>Show more ({shown.length - limit} left)</button>}
        </div>
        </>}
        {picked.length > 0 && kind !== "links" && kind !== "protected" && (
          <div className="selbar" role="toolbar" aria-label="Ticked files">
            <strong>{picked.length} selected</strong>
            <button className="linkish" onClick={() => setTicked(new Set(shown.map((f) => f.id)))}>Select all {shown.length}</button>
            <button className="linkish" onClick={() => setTicked(new Set())}>Clear</button>
            <span className="selbar-actions">
              <GroupPicker groups={groups} n={picked.length} noun="file" add={(g) => api.addFilesToGroup(g, picked.map((f) => f.id))} onDone={done} />
              <button className="btn" onClick={() => setDialog({ kind: "attach", ids: picked.map((f) => f.id) })}>Attach to session…</button>
              <button className="btn danger-line" onClick={() => setDialog({ kind: "delete", ids: picked.map((f) => f.id) })}>Delete…</button>
            </span>
          </div>
        )}
      </main>

      {kind !== "links" && kind !== "protected" && (file
        ? <FileDetail key={`${file.id}${vault?.open}`} open={!!vault?.open} file={file} session={sessions.get(file.session_id)} groups={groups} onChanged={done}
            onAttach={() => setDialog({ kind: "attach", ids: [file.id] })} onDelete={() => setDialog({ kind: "delete", ids: [file.id] })} />
        : <section className="detail" />)}
      {dialog?.kind === "attach" && <AttachDialog ids={dialog.ids} sessions={rows.filter((r) => !r.hidden)} onClose={() => setDialog(null)} onDone={done} />}
      {dialog?.kind === "delete" && <DeleteFilesDialog ids={dialog.ids} listed={listed(dialog.ids)} onClose={() => setDialog(null)} onDone={done} />}
      {dialog?.kind === "clean" && <CleanUpDialog onClose={() => setDialog(null)} onDone={done} />}
    </div>
  );
}

// The middle of a file card: what kind of file it is, at a glance.
function KindIcon({ kind, ext }: { kind: Kind; ext: string }) {
  const common = { width: 64, height: 64, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: 1.5, strokeLinecap: "round" as const, strokeLinejoin: "round" as const, "aria-hidden": true };
  return (
    <span className="kindicon">
      {kind === "paste" ? (
        <svg {...common}><rect x="6" y="4" width="12" height="17" rx="2" /><path d="M9 4.5V3.8A.8.8 0 0 1 9.8 3h4.4a.8.8 0 0 1 .8.8v.7a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1Z" /><path d="M9 10h6M9 13.5h6M9 17h3.5" /></svg>
      ) : kind === "edited" ? (
        <svg {...common}><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h4" /><path d="M14 3v5h5" /><path d="M19 8v2" /><path d="M8.5 12h5M8.5 15.5h2.5" /><path d="m18.6 13.4 2 2-5.1 5.1-2.6.6.6-2.6Z" /></svg>
      ) : (
        <svg {...common}><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8Z" /><path d="M14 3v5h5" /><path d="M8.5 12.5h7M8.5 16h7" /></svg>
      )}
      {ext && <span className="kindext">{ext}</span>}
    </span>
  );
}

export function Lock() {
  return (
    <svg className="lock" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" aria-label="Locked" role="img">
      <rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" />
    </svg>
  );
}
