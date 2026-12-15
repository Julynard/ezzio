import { useId, useRef, useState } from "react";
import { api, type Group } from "../api";
import { act, count, notify } from "../ui/notify";
import { GROUP_COLORS } from "./model";

type Props = {
  groups: Group[];
  // How many things are being added, what they are, and how to add them.
  n: number;
  noun: string;
  add: (group: number) => Promise<void>;
  onDone: () => void;
  small?: boolean;
};

// "+ Add to group": a panel with the existing groups and a new one to make.
export function GroupPicker({ groups, n, noun, add: addTo, onDone, small }: Props) {
  const id = useId();
  const panel = useRef<HTMLDivElement>(null);
  const [name, setName] = useState("");
  const [color, setColor] = useState(GROUP_COLORS[groups.length % GROUP_COLORS.length]);

  const add = async (group: number, groupName: string) => {
    panel.current?.hidePopover();
    if (await act(() => addTo(group), `Added ${count(n, noun)} to ${groupName}`)) onDone();
  };
  const create = async () => {
    const made = name.trim();
    try {
      const group = await api.createGroup(made, color);
      setName("");
      await add(group, made);
    } catch (e) {
      notify(String(e), "error");
    }
  };

  return (
    <>
      <button type="button" className={small ? "chip-add" : "btn"} popoverTarget={id}>+ Add to group</button>
      <div ref={panel} id={id} popover="auto" className="menu picker">
        {groups.map((g) => (
          <button key={g.id} type="button" onClick={() => add(g.id, g.name)}><i className="swatch" style={{ background: g.color }} />{g.name}</button>
        ))}
        {groups.length > 0 && <hr />}
        <form onSubmit={(e) => { e.preventDefault(); if (name.trim()) create(); }}>
          <input className="field" aria-label="New group name" placeholder="New group" value={name} onChange={(e) => setName(e.target.value)} />
          <div className="swatches">
            {GROUP_COLORS.map((c) => (
              <button key={c} type="button" aria-label={`Colour ${c}`} aria-pressed={c === color} className={c === color ? "swatch-btn on" : "swatch-btn"} style={{ background: c }} onClick={() => setColor(c)} />
            ))}
          </div>
          <button className="btn primary" disabled={!name.trim()}>Create and add</button>
        </form>
      </div>
    </>
  );
}
