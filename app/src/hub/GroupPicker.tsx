import { useState } from "react";
import { api, type Group } from "../api";
import { GROUP_COLORS } from "./model";

// "+ Add to group": pick an existing group or make a new one.
export function GroupPicker({ groups, ids, onDone, small }: { groups: Group[]; ids: string[]; onDone: () => void; small?: boolean }) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [color, setColor] = useState(GROUP_COLORS[groups.length % GROUP_COLORS.length]);
  const [error, setError] = useState("");

  const add = async (group: number) => {
    try {
      await api.addToGroup(group, ids);
      setOpen(false);
      onDone();
    } catch (e) {
      setError(String(e));
    }
  };
  const create = async () => {
    try {
      const id = await api.createGroup(name, color);
      setName("");
      await add(id);
    } catch (e) {
      setError(String(e));
    }
  };

  if (!open) return <button className={small ? "chip-add" : "btn"} onClick={() => { setOpen(true); setError(""); }}>+ Add to group</button>;
  return (
    <div className="card picker">
      {groups.map((g) => (
        <button key={g.id} className="side-item" onClick={() => add(g.id)}>
          <span><i className="swatch" style={{ background: g.color }} />{g.name}</span>
          <span className="count">{g.count}</span>
        </button>
      ))}
      <div className="row-line">
        <input className="field" placeholder="New group name" value={name} onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && name.trim()) create(); if (e.key === "Escape") setOpen(false); }} />
      </div>
      <div className="swatches">
        {GROUP_COLORS.map((c) => (
          <button key={c} aria-label={`Colour ${c}`} className={c === color ? "swatch-btn on" : "swatch-btn"} style={{ background: c }} onClick={() => setColor(c)} />
        ))}
      </div>
      {error && <span className="error">{error}</span>}
      <div className="actions">
        <button className="btn" onClick={() => setOpen(false)}>Cancel</button>
        <button className="btn primary" disabled={!name.trim()} onClick={create}>Create and add</button>
      </div>
    </div>
  );
}
