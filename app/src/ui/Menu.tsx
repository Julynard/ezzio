import { useId, useRef } from "react";

export type MenuItem = { label: string; run: () => void; danger?: boolean } | "line";

// A "⋯" button that opens a small panel of actions next to it. The browser
// closes it on a click outside or Escape, and puts focus back on the button.
export function Menu({ label, items }: { label: string; items: MenuItem[] }) {
  const id = useId();
  const panel = useRef<HTMLDivElement>(null);
  return (
    <>
      <button type="button" className="icon-mini menu-btn" aria-label={label} title={label} popoverTarget={id}>⋯</button>
      <div ref={panel} id={id} popover="auto" className="menu">
        {items.map((it, i) => it === "line"
          ? <hr key={i} />
          : (
            <button key={it.label} type="button" className={it.danger ? "danger" : undefined}
              onClick={() => { panel.current?.hidePopover(); it.run(); }}>{it.label}</button>
          ))}
      </div>
    </>
  );
}
