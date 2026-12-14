import type { NumberedUnread, SessionRow } from "../api";

// What the tray popover lists: finished (numbered like the badge) and the
// sessions worth a glance (running first, then pinned), each once.
export function popoverSections(unread: NumberedUnread[], rows: SessionRow[]) {
  const finished = [...unread]
    .sort((a, b) => a.n - b.n)
    .map((u) => ({ n: u.n, id: u.entry.session_id, title: u.entry.title, project: u.entry.project, at: u.entry.stopped_at }));
  const done = new Set(finished.map((f) => f.id));
  const visible = rows.filter((r) => !r.hidden && !done.has(r.id));
  const active = [...visible.filter((r) => r.running), ...visible.filter((r) => !r.running && r.pinned)];
  return { finished, active };
}
