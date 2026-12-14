import { useEffect, useMemo, useState } from "react";
import { api, onDirsReady, onIndexChanged, onUnreadChanged, type SessionRow } from "../api";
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
  const q = query.trim().toLowerCase();
  const visible = useMemo(() => {
    const base = filterRows(rows, filter, null, project);
    return q ? base.filter((r) => r.title.toLowerCase().includes(q) || r.project.toLowerCase().includes(q)) : base;
  }, [rows, filter, project, q]);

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
      <SessionList title={title} rows={visible} selected={sel?.id ?? null} onSelect={setSelected} loading={loading} />
      <Detail row={sel} prompts={prompts} />
    </div>
  );
}
