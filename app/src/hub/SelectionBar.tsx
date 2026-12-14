import { api, type Group } from "../api";
import { useState } from "react";
import { DeleteDialog } from "./DeleteDialog";
import { GroupPicker } from "./GroupPicker";

export function SelectionBar({ ids, groups, onDone, onClear }: { ids: string[]; groups: Group[]; onDone: () => void; onClear: () => void }) {
  const run = (f: () => Promise<void>) => f().then(onDone);
  const [confirm, setConfirm] = useState(false);
  return (
    <div className="selbar" role="toolbar" aria-label="Selected sessions">
      <strong>{ids.length} selected</strong>
      <GroupPicker groups={groups} ids={ids} onDone={onDone} />
      <button className="btn" onClick={() => run(() => api.setArchived(ids, true))}>Archive</button>
      <button className="btn" onClick={() => run(() => api.setHidden(ids, true))}>Hide</button>
      <button className="btn" onClick={() => setConfirm(true)}>Delete…</button>
      <button className="btn" onClick={onClear}>Clear selection</button>
      {confirm && <DeleteDialog ids={ids} title={null} onClose={() => setConfirm(false)} onDone={onDone} />}
    </div>
  );
}
