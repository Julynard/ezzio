import { useEffect, useMemo, useState } from "react";
import { api, onDirsReady, onIndexChanged, onUnreadChanged, type Group, type SearchHit, type SessionRow } from "../api";
import { Detail } from "./Detail";
import { FILTERS, filterCounts, filterRows, narrowRows, nextSelection, recentProjects, sortRows, type Filter, type HubRow, type ListFilters, type Selection, type SortBy } from "./model";
import { ListTools } from "./ListTools";
import { SelectionBar } from "./SelectionBar";
import { SessionList } from "./SessionList";
import { Sidebar } from "./Sidebar";
import { useRowDrag } from "./drag";
import { useCallback } from "react";

function toHubRow(s: SessionRow): HubRow {
  return {
    id: s.id,
    title: s.title,
    aiTitle: s.ai_title,
    project: s.project,
    lastActivity: s.last_activity,
    startedAt: s.started_at,
    orgIds: s.org_ids,
    status: s.gone ? "gone" : s.running ? "running" : s.unread_n ? "unread" : "done",
    unreadN: s.unread_n,
    pinned: s.pinned,
    archived: s.archived,
    hidden: s.hidden,
    groupIds: s.group_ids,
    fromArchive: s.from_archive,
    background: s.background.length,
  };
}

function GroupActions({ group, onChanged, onDeleted }: { group: Group; onChanged: () => void; onDeleted: () => void }) {
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(group.name);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => { setRenaming(false); setConfirm(false); setName(group.name); setError(""); }, [group.id, group.name]);
  if (renaming) {
    return (
      <span className="row-line">
        <input className="field" autoFocus value={name} onChange={(e) => setName(e.target.value)}
          onKeyDown={async (e) => {
            if (e.key === "Escape") setRenaming(false);
            if (e.key === "Enter") {
              try { await api.renameGroup(group.id, name); setRenaming(false); onChanged(); } catch (err) { setError(String(err)); }
            }
          }} />
        {error && <span className="error">{error}</span>}
      </span>
    );
  }
  return (
    <span className="row-line">
      <button className="linkish" onClick={() => setRenaming(true)}>Rename group</button>
      <button className="linkish danger" onClick={async () => {
        if (!confirm) { setConfirm(true); return; }
        await api.deleteGroup(group.id);
        onDeleted();
      }}>{confirm ? "Click again to delete (sessions stay)" : "Delete group"}</button>
    </span>
  );
}

export function Hub({ query, focus }: { query: string; focus?: { id: string; at: number } | null }) {
  const [sessions, setSessions] = useState<SessionRow[]>([]);
  const [groups, setGroups] = useState<Group[]>([]);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState<Filter>("all");
  const [groupId, setGroupId] = useState<number | null>(null);
  const [project, setProject] = useState<string | null>(null);
  const [narrow, setNarrow] = useState<ListFilters>({ org: null, when: "any" });
  const [sort, setSort] = useState<SortBy>(() => (localStorage.getItem("ezzio.sort") === "created" ? "created" : "updated"));
  const [sel, setSel] = useState<Selection>({ ids: [], anchor: null });

  const refresh = async () => {
    try {
      const [s, g] = await Promise.all([api.listSessions(), api.listGroups()]);
      setSessions(s);
      setGroups(g);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    refresh();
    const subs = [onUnreadChanged(() => refresh()), onDirsReady(refresh), onIndexChanged(refresh)];
    // "Running" ends 10 minutes after the last activity even if no file changes.
    const tick = setInterval(refresh, 60_000);
    return () => { clearInterval(tick); subs.forEach((p) => p.then((off) => off())); };
  }, []);

  // Asked to show one session (from the tray): clear filters and select it.
  useEffect(() => {
    if (!focus) return;
    setFilter("all");
    setProject(null);
    setGroupId(null);
    setNarrow({ org: null, when: "any" });
    setSel({ ids: [focus.id], anchor: focus.id });
  }, [focus?.at]);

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
    if (!q) return sortRows(narrowRows(filterRows(rows, filter, groupId, project), narrow, sort), sort);
    if (!hits) return [];
    // Search covers archived and deleted sessions too; hidden ones never show.
    const byId = new Map(rows.map((r) => [r.id, r]));
    const found = hits
      .map((h) => byId.get(h.session_id))
      .filter((r): r is HubRow => !!r && !r.hidden && (groupId === null || r.groupIds.includes(groupId)) && (project === null || r.project === project));
    return narrowRows(found, narrow, sort);
  }, [rows, filter, groupId, project, narrow, sort, q, hits]);
  const snippets = useMemo(() => new Map((hits ?? []).map((h) => [h.session_id, h.snippet])), [hits]);

  const selectedIds = sel.ids.filter((id) => visible.some((r) => r.id === id));
  const primary = visible.find((r) => r.id === (selectedIds.length === 1 ? selectedIds[0] : sel.anchor)) ?? (selectedIds.length === 0 ? visible[0] : undefined) ?? null;
  const group = groups.find((g) => g.id === groupId) ?? null;
  const title = q
    ? `Results for “${q}”`
    : group?.name ?? (filter === "all" ? project ?? "Recent sessions" : FILTERS.find((f) => f.id === filter)?.label ?? "");
  const projects = useMemo(() => recentProjects(filterRows(rows, "all", null, null)), [rows]);

  const onDrop = useCallback((group: number, ids: string[]) => {
    api.addToGroup(group, ids).then(refresh);
  }, []);
  const rowDrag = useRowDrag(onDrop);

  const onClick = (id: string, mode: "single" | "toggle" | "range") => {
    if (rowDrag.justDragged()) return;
    setSel((cur) => nextSelection(cur, id, mode, visible.map((r) => r.id)));
    const row = rows.find((r) => r.id === id);
    if (mode === "single" && row?.status === "unread") api.markRead(id).then(refresh);
  };

  return (
    <div className={rowDrag.drag ? "panes dragging" : "panes"}>
      {rowDrag.drag && (
        <div className="drag-ghost" style={{ left: rowDrag.drag.at.x + 12, top: rowDrag.drag.at.y + 8 }}>
          {rowDrag.drag.ids.length === 1 ? "1 session" : `${rowDrag.drag.ids.length} sessions`} · drop on a group
        </div>
      )}
      <Sidebar
        filter={filter}
        counts={filterCounts(rows)}
        onFilter={(f) => { setFilter(f); setGroupId(null); }}
        groups={groups}
        groupId={groupId}
        onGroup={(id) => { setGroupId(id); setProject(null); setFilter("all"); }}
        onGroupsChanged={refresh}
        projects={projects}
        project={project}
        onProject={(p) => { setProject(p); setGroupId(null); setFilter("all"); }}
        dropGroup={rowDrag.overGroup}
      />
      <SessionList
        title={title}
        actions={group && !q ? <GroupActions group={group} onChanged={refresh} onDeleted={() => { setGroupId(null); refresh(); }} /> : undefined}
        rows={visible}
        by={sort}
        tools={
          <ListTools filters={narrow} onFilters={setNarrow} project={project} projects={projects.map((p) => p.project)} onProject={setProject}
            sort={sort} onSort={(v) => { setSort(v); localStorage.setItem("ezzio.sort", v); }} searching={!!q} />
        }
        snippets={q ? snippets : undefined}
        selected={selectedIds.length ? selectedIds : primary ? [primary.id] : []}
        onClick={onClick}
        onDragStart={rowDrag.start}
        loading={loading || (!!q && hits === null)}
        bar={selectedIds.length > 1 ? (
          <SelectionBar ids={selectedIds} groups={groups} onDone={() => { setSel({ ids: [], anchor: null }); refresh(); }} onClear={() => setSel({ ids: [], anchor: null })} />
        ) : undefined}
      />
      {selectedIds.length > 1
        ? <section className="detail"><p className="meta">{selectedIds.length} sessions selected. Use the bar above the list to group, archive or hide them.</p></section>
        : <Detail row={primary} prompts={primary ? sessions.find((s) => s.id === primary.id)?.prompts ?? null : null}
            background={primary ? sessions.find((s) => s.id === primary.id)?.background ?? [] : []} groups={groups} onChanged={refresh} />}
    </div>
  );
}
