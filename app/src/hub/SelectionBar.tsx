import { useState } from "react";
import { api, type Group } from "../api";
import { Menu, type MenuItem } from "../ui/Menu";
import { act, count } from "../ui/notify";
import { DeleteDialog } from "./DeleteDialog";
import { GroupPicker } from "./GroupPicker";
import type { HubRow } from "./model";

type Props = {
  rows: HubRow[];
  groups: Group[];
  // The group being viewed, to take sessions out of it.
  group: Group | null;
  onDone: () => void;
  onClear: () => void;
};

// What can be done to every ticked session at once, below the list.
export function SelectionBar({ rows, groups, group, onDone, onClear }: Props) {
  const [confirm, setConfirm] = useState(false);
  const ids = rows.map((r) => r.id);
  const n = count(ids.length, "session");
  const run = async (f: () => Promise<unknown>, done: string) => { if (await act(f, done)) onDone(); };
  // With everything already archived (pinned, hidden), the action undoes it.
  const archived = rows.every((r) => r.archived);
  const pinned = rows.every((r) => r.pinned);
  const hidden = rows.every((r) => r.hidden);
  const unread = rows.filter((r) => r.status === "unread");
  const items: MenuItem[] = [
    { label: pinned ? "Unpin" : "Pin", run: () => run(() => api.setPinned(ids, !pinned), `${pinned ? "Unpinned" : "Pinned"} ${n}`) },
    { label: hidden ? "Unhide" : "Hide", run: () => run(() => api.setHidden(ids, !hidden), `${hidden ? "Unhid" : "Hid"} ${n}`) },
  ];
  if (unread.length) items.push({ label: "Mark read", run: () => run(() => Promise.all(unread.map((r) => api.markRead(r.id))), `Marked ${count(unread.length, "session")} read`) });
  if (group) items.push("line", { label: `Remove from ${group.name}`, run: () => run(() => api.removeFromGroup(group.id, ids), `Removed ${n} from ${group.name}`) });
  return (
    <div className="selbar" role="toolbar" aria-label="Ticked sessions">
      <strong>{ids.length} selected</strong>
      <button className="linkish" onClick={onClear}>Clear</button>
      <span className="selbar-actions">
        <GroupPicker groups={groups} n={ids.length} noun="session" add={(g) => api.addToGroup(g, ids)} onDone={onDone} />
        <button className="btn" onClick={() => run(() => api.setArchived(ids, !archived), `${archived ? "Unarchived" : "Archived"} ${n}`)}>{archived ? "Unarchive" : "Archive"}</button>
        <button className="btn danger-line" onClick={() => setConfirm(true)}>Delete…</button>
        <Menu label="More actions for the ticked sessions" items={items} />
      </span>
      {confirm && <DeleteDialog ids={ids} title={rows.length === 1 ? rows[0].title : null} onClose={() => setConfirm(false)} onDone={onDone} />}
    </div>
  );
}
