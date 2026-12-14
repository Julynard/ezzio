// Pure logic behind the session hub: filters, counts, badges and labels.

export type Status = "running" | "unread" | "done" | "gone";
export type Filter = "all" | "unread" | "running" | "background" | "pinned" | "gone" | "archived" | "hidden";

export type HubRow = {
  id: string;
  title: string;
  aiTitle: string | null;
  project: string;
  lastActivity: string | null;
  orgIds: string[];
  status: Status;
  unreadN: number | null;
  pinned: boolean;
  archived: boolean;
  hidden: boolean;
  groupIds: number[];
  fromArchive?: boolean;
  // Background tasks (commands, sub-agents) still running in this session.
  background: number;
};

export const FILTERS: { id: Filter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "unread", label: "Done · unread" },
  { id: "running", label: "Running" },
  { id: "background", label: "Background tasks" },
  { id: "pinned", label: "Pinned" },
  { id: "gone", label: "Deleted · prompts only" },
  { id: "archived", label: "Archived" },
  { id: "hidden", label: "Hidden" },
];

function matches(r: HubRow, f: Filter): boolean {
  if (f === "hidden") return r.hidden;
  if (r.hidden) return false;
  if (f === "archived") return r.archived;
  if (r.archived) return false;
  switch (f) {
    case "all":
      return true;
    case "pinned":
      return r.pinned;
    case "background":
      return r.background > 0;
    default:
      return r.status === f;
  }
}

export function filterRows(rows: HubRow[], f: Filter, groupId: number | null, project: string | null): HubRow[] {
  return rows.filter(
    (r) =>
      matches(r, f) &&
      (groupId === null || r.groupIds.includes(groupId)) &&
      (project === null || r.project === project),
  );
}

export function filterCounts(rows: HubRow[]): Record<Filter, number> {
  const out = {} as Record<Filter, number>;
  for (const { id } of FILTERS) out[id] = rows.filter((r) => matches(r, id)).length;
  return out;
}

export function projectCounts(rows: HubRow[]): { project: string; count: number }[] {
  const m = new Map<string, number>();
  for (const r of rows) m.set(r.project, (m.get(r.project) ?? 0) + 1);
  return [...m]
    .map(([project, count]) => ({ project, count }))
    .sort((a, b) => b.count - a.count || a.project.localeCompare(b.project));
}

// Mockup badge colours (fg, bg, border), picked by a stable hash of the org id
// until M4 lets the user name and colour accounts.
const PALETTE = [
  { fg: "#B9CEFF", bg: "#16233F", border: "#5B8DEF" },
  { fg: "#F5C08E", bg: "#3A2614", border: "#E8964A" },
  { fg: "#A7E8C9", bg: "#12301F", border: "#4CC38A" },
  { fg: "#E2C6FF", bg: "#2A1840", border: "#C084FC" },
];

export function orgBadge(orgId: string): { label: string; fg: string; bg: string; border: string } {
  let h = 0;
  for (const ch of orgId) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return { label: orgId.slice(0, 4), ...PALETTE[h % PALETTE.length] };
}

const LABELS: Record<Status, string> = {
  running: "Running",
  unread: "Done · unread",
  done: "Done",
  gone: "Transcript deleted",
};

export function statusLabel(s: Status): string {
  return LABELS[s];
}

export type Selection = { ids: string[]; anchor: string | null };

// Selection after a click: plain, Ctrl/Cmd (toggle) or Shift (range from the anchor).
export function nextSelection(cur: Selection, id: string, mode: "single" | "toggle" | "range", order: string[]): Selection {
  if (mode === "toggle") {
    const ids = cur.ids.includes(id) ? cur.ids.filter((x) => x !== id) : [...cur.ids, id];
    return { ids, anchor: id };
  }
  if (mode === "range" && cur.anchor !== null && order.includes(cur.anchor)) {
    const [a, b] = [order.indexOf(cur.anchor), order.indexOf(id)].sort((x, y) => x - y);
    return { ids: order.slice(a, b + 1), anchor: cur.anchor };
  }
  return { ids: [id], anchor: id };
}

export const GROUP_COLORS = ["#E8964A", "#5B8DEF", "#4CC38A", "#C084FC", "#F472B6", "#FACC15"];

export type DeletePreviewLike = { linux_distros: string[]; recycle_bin: boolean; running: string[]; archive_only: number };
export type DeleteReportLike = { deleted: string[]; refused_running: string[]; failed: [string, string][] };

// Where a delete sends things, in words. Ezzio's own copy of a transcript
// Claude Code already removed can't be restored, so the text says so.
export function deleteWhere(p: DeletePreviewLike): string {
  const parts: string[] = [];
  if (p.linux_distros.length)
    parts.push(`Moves the transcript to the Linux trash in ${p.linux_distros.join(", ")} (~/.local/share/Trash). You can restore it from there.`);
  if (p.recycle_bin) parts.push("Moves the transcript to the Recycle Bin. You can restore it from the Recycle Bin.");
  if (p.archive_only === 1 && parts.length === 0)
    parts.push("Claude Code already deleted this transcript; Ezzio's saved copy will be deleted for good.");
  else if (p.archive_only > 0)
    parts.push(`${p.archive_only} ${p.archive_only === 1 ? "session exists" : "sessions exist"} only as Ezzio's saved copy; ${p.archive_only === 1 ? "that copy" : "those copies"} will be deleted for good.`);
  return parts.length ? parts.join(" ") : "Removes it from Ezzio.";
}

// After a delete: close only when everything went; otherwise keep the dialog open with what happened.
export function deleteOutcome(r: DeleteReportLike): { close: boolean; message: string } {
  if (!r.failed.length && !r.refused_running.length) return { close: true, message: "" };
  const parts: string[] = [];
  if (r.deleted.length) parts.push(`Deleted ${r.deleted.length}.`);
  if (r.failed.length) parts.push(`Couldn't delete ${r.failed.length}: ${r.failed.map(([, m]) => m).join("; ")}.`);
  if (r.refused_running.length) parts.push(`${r.refused_running.length} running, not deleted.`);
  return { close: false, message: parts.join(" ") };
}

// Projects with their session counts, most recently used first (projects
// with no dated session last, by name).
export function recentProjects(rows: HubRow[]): { project: string; count: number }[] {
  const m = new Map<string, { count: number; last: string }>();
  for (const r of rows) {
    const cur = m.get(r.project) ?? { count: 0, last: "" };
    cur.count += 1;
    if (r.lastActivity && r.lastActivity > cur.last) cur.last = r.lastActivity;
    m.set(r.project, cur);
  }
  return [...m]
    .sort((a, b) => b[1].last.localeCompare(a[1].last) || a[0].localeCompare(b[0]))
    .map(([project, v]) => ({ project, count: v.count }));
}
