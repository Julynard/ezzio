import { useEffect, useMemo, useState } from "react";
import { api, onDirsReady, onIndexChanged, onUnreadChanged, type SearchHit, type SessionRow } from "../api";
import { Detail } from "./Detail";
import { FILTERS, filterCounts, filterRows, projectCounts, type Filter, type HubRow } from "./model";
import { SessionList } from "./SessionList";
import { Sidebar } from "./Sidebar";

function toHubRow(s: SessionRow): HubRow {
  return {
    id: s.id,
    title: s.title,
    aiTitle: null,
    project: s.project,
    lastActivity: s.last_activity,
    orgIds: s.org_ids,
    status: s.gone ? "gone" : s.running ? "running" : s.unread_n ? "unread" : "done",
    unreadN: s.unread_n,
    pinned: false,
    archived: false,
    hidden: false,
    groupIds: [],
  };
}

export function Hub({ query }: { query: string }) {
  const [sessions, setSessions] = useState<SessionRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState<Filter>("all");
  const [project, setProject] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);

  const refresh = async () => {
    try {
      setSessions(await api.listSessions());
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    refresh();
    const subs = [onUnreadChanged(() => refresh()), onDirsReady(refresh), onIndexChanged(refresh)];
    return () => { subs.forEach((p) => p.then((off) => off())); };
  }, []);

  const rows = useMemo(() => sessions.map(toHubRow), [sessions]);
  const q = query.trim();
  const [hits, setHits] = useState<SearchHit[] | null>(null);
  useEffect(() => {
    if (!q) { setHits(null); return; }
    let live = true;
    const t = setTimeout(() => {
      api.search(q).then((h) => live && setHits(h), () => live && setHits([]));
    }, 150);
    return () => { live = false; clearTimeout(t); };
  }, [q, sessions]);

  const visible = useMemo(() => {
    if (!q) return filterRows(rows, filter, null, project);
    if (!hits) return [];
    // Search covers archived and deleted sessions too; hidden ones never show.
    const byId = new Map(rows.map((r) => [r.id, r]));
    return hits
      .map((h) => byId.get(h.session_id))
      .filter((r): r is HubRow => !!r && !r.hidden && (project === null || r.project === project));
  }, [rows, filter, project, q, hits]);
  const snippets = useMemo(() => new Map((hits ?? []).map((h) => [h.session_id, h.snippet])), [hits]);

  const sel = visible.find((r) => r.id === selected) ?? visible[0] ?? null;
  const prompts = sel ? sessions.find((s) => s.id === sel.id)?.prompts ?? null : null;
  const title = q
    ? `Results for “${query.trim()}”`
    : project ?? FILTERS.find((f) => f.id === filter)?.label ?? "All";

  return (
    <div className="panes">
      <Sidebar
        filter={filter}
        counts={filterCounts(rows)}
        onFilter={(f) => { setFilter(f); setProject(null); }}
        projects={projectCounts(filterRows(rows, "all", null, null))}
        project={project}
        onProject={setProject}
      />
      <SessionList
        title={title}
        rows={visible}
        snippets={q ? snippets : undefined}
        selected={sel?.id ?? null}
        onSelect={setSelected}
        loading={loading || (!!q && hits === null)}
      />
      <Detail row={sel} prompts={prompts} />
    </div>
  );
}
