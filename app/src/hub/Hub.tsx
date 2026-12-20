import { useEffect, useMemo, useState } from "react";
import { api, onDirsReady, onIndexChanged, onUnreadChanged, type Group, type SearchHit, type SessionRow } from "../api";
import { Detail } from "./Detail";
import { FILTERS, filterCounts, filterRows, narrowRows, nextSelection, recentProjects, sortRows, type Filter, type HubRow, type ListFilters, type OnlySessions, type Selection, type SortBy } from "./model";
import { ListTools } from "./ListTools";
import { SelectionBar } from "./SelectionBar";
import { SessionList } from "./SessionList";
import { Sidebar } from "./Sidebar";
import { useRowDrag } from "./drag";
import { act, count } from "../ui/notify";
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
  useEffect(() => { setRenaming(false); setConfirm(false); setName(group.name); }, [group.id, group.name]);
  if (renaming) {
    return (
      <span className="row-line">
        <input className="field" autoFocus value={name} onChange={(e) => setName(e.target.value)}
          onKeyDown={async (e) => {
            if (e.key === "Escape") setRenaming(false);
            if (e.key === "Enter") {
              if (await act(() => api.renameGroup(group.id, name), `Group renamed to ${name.trim()}`)) { setRenaming(false); onChanged(); }
            }
          }} />
      </span>
    );
  }
  return (
    <span className="row-line">
      <button className="linkish" onClick={() => setRenaming(true)}>Rename group</button>
      <button className="linkish danger" onClick={async () => {
        if (!confirm) { setConfirm(true); return; }
        if (await act(() => api.deleteGroup(group.id), `Group ${group.name} deleted`)) onDeleted();
      }}>{confirm ? "Click again to delete (sessions stay)" : "Delete group"}</button>
    </span>
  );
}

type Props = { query: string; focus?: { id: string; at: number } | null; only: OnlySessions | null; onClearOnly: () => void };

export function Hub({ query, focus, only, onClearOnly }: Props) {
  const [sessions, setSessions] = useState<SessionRow[]>([]);
  const [groups, setGroups] = useState<Group[]>([]);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState<Filter>("all");
  const [groupId, setGroupId] = useState<number | null>(null);
  const [project, setProject] = useState<string | null>(null);
  const [narrow, setNarrow] = useState<ListFilters>({ org: null, when: "any" });
  const [sort, setSort] = useState<SortBy>(() => (localStorage.getItem("ezzio.sort") === "created" ? "created" : "updated"));
  // The session shown in the detail pane; ticked sessions are separate.
  const [current, setCurrent] = useState<string | null>(null);
  const [ticked, setTicked] = useState<Selection>({ ids: [], anchor: null });

  const [failed, setFailed] = useState("");
  const refresh = async () => {
    try {
      const [s, g] = await Promise.all([api.listSessions(), api.listGroups()]);
      setSessions(s);
      setGroups(g);
      setFailed("");
    } catch (e) {
      setFailed(String(e));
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
    setCurrent(focus.id);
    setTicked({ ids: [], anchor: null });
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
    const wanted = (r: HubRow) => !only || only.ids.has(r.id);
    if (!q) return sortRows(narrowRows(filterRows(rows, filter, groupId, project), narrow, sort), sort).filter(wanted);
    if (!hits) return [];
    // Search covers archived and deleted sessions too; hidden ones never show.
    const byId = new Map(rows.map((r) => [r.id, r]));
    const found = hits
      .map((h) => byId.get(h.session_id))
      .filter((r): r is HubRow => !!r && !r.hidden && (groupId === null || r.groupIds.includes(groupId)) && (project === null || r.project === project));
    return narrowRows(found, narrow, sort).filter(wanted);
  }, [only, rows, filter, groupId, project, narrow, sort, q, hits]);
  const snippets = useMemo(() => new Map((hits ?? []).map((h) => [h.session_id, h.snippet])), [hits]);

  // Only what the list shows is ticked: filtered-out sessions are never changed.
  const checkedRows = useMemo(() => { const t = new Set(ticked.ids); return visible.filter((r) => t.has(r.id)); }, [visible, ticked]);
  const checked = useMemo(() => new Set(checkedRows.map((r) => r.id)), [checkedRows]);
  const primary = visible.find((r) => r.id === current) ?? visible[0] ?? null;
  const group = groups.find((g) => g.id === groupId) ?? null;
  const title = q
    ? `Results for “${q}”`
    : group?.name ?? (filter === "all" ? project ?? "Recent sessions" : FILTERS.find((f) => f.id === filter)?.label ?? "");
  const counts = useMemo(() => filterCounts(rows), [rows]);
  const projects = useMemo(() => recentProjects(filterRows(rows, "all", null, null)), [rows]);

  const onDrop = useCallback((group: number, ids: string[]) => {
    act(() => api.addToGroup(group, ids), `Added ${count(ids.length, "session")} to the group`).then(refresh);
  }, []);
  const rowDrag = useRowDrag(onDrop);

  const order = () => visible.map((r) => r.id);
  // Shift adds everything from the last ticked session to this one.
  const extend = (id: string, from: string | null) => {
    const range = nextSelection({ ids: [], anchor: from }, id, "range", order());
    setTicked({ ids: [...new Set([...checked, ...range.ids])], anchor: id });
  };
  const onCheck = (ids: string[], on: boolean, range = false) => {
    if (on && range && ids.length === 1) return extend(ids[0], ticked.anchor);
    const rest = [...checked].filter((id) => !ids.includes(id));
    setTicked({ ids: on ? [...rest, ...ids] : rest, anchor: ids[ids.length - 1] ?? null });
  };

  // A click shows the session; Ctrl and Shift tick, like the checkboxes.
  const onClick = (id: string, mode: "single" | "toggle" | "range") => {
    if (rowDrag.justDragged()) return;
    if (mode === "toggle") return onCheck([id], !checked.has(id));
    if (mode === "range") return extend(id, ticked.anchor ?? primary?.id ?? null);
    setCurrent(id);
    const row = rows.find((r) => r.id === id);
    if (row?.status === "unread") api.markRead(id).then(refresh);
  };
  const clearTicks = () => setTicked({ ids: [], anchor: null });

  return (
    <div className={rowDrag.drag ? "panes dragging" : "panes"}>
      {rowDrag.drag && (
        <div className="drag-ghost" style={{ left: rowDrag.drag.at.x + 12, top: rowDrag.drag.at.y + 8 }}>
          {rowDrag.drag.ids.length === 1 ? "1 session" : `${rowDrag.drag.ids.length} sessions`} · drop on a group
        </div>
      )}
      <Sidebar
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
          <ListTools only={only?.label ?? null} onClearOnly={onClearOnly} status={filter} counts={counts} onStatus={setFilter} filters={narrow} onFilters={setNarrow} project={project} projects={projects} onProject={setProject}
            sort={sort} onSort={(v) => { setSort(v); localStorage.setItem("ezzio.sort", v); }} searching={!!q} />
        }
        snippets={q ? snippets : undefined}
        current={primary?.id ?? null}
        checked={checked}
        onCheck={onCheck}
        onClick={onClick}
        onDragStart={rowDrag.start}
        loading={loading || (!!q && hits === null)}
        empty={failed
          ? <p className="empty" role="alert">Ezzio couldn't read your sessions: {failed} <button className="linkish inherit" onClick={refresh}>Try again</button></p>
          : sessions.length === 0
            ? <div className="empty welcome"><p><strong>No Claude Code sessions yet.</strong></p><p>Start one with <strong>+ New session</strong> above. Sessions you run in any other terminal show up here too.</p></div>
            : undefined}
        bar={checkedRows.length > 0 && <SelectionBar rows={checkedRows} groups={groups} group={group} onDone={() => { clearTicks(); refresh(); }} onClear={clearTicks} />}
      />
      <Detail none={!loading && !failed && sessions.length === 0} row={primary} prompts={primary ? sessions.find((s) => s.id === primary.id)?.prompts ?? null : null}
        background={primary ? sessions.find((s) => s.id === primary.id)?.background ?? [] : []} groups={groups} onChanged={refresh} />
    </div>
  );
}
