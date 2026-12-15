import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { matchOptions, type Option } from "./match";

type Props = {
  label: string;
  value: string;
  options: Option[];
  onChange: (value: string) => void;
  // Shown before the value on the button ("Sort: Last updated").
  prefix?: string;
  // Marks a filter that is narrowing the list.
  active?: boolean;
  // Form fields are as tall as text boxes; filters are smaller.
  field?: boolean;
};

// Every dropdown in Ezzio: a button that opens a list with a search box.
// Arrow keys move, Enter picks; Escape or a click outside closes it.
export function Dropdown({ label, value, options, onChange, prefix, active, field }: Props) {
  const id = useId();
  const panel = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState("");
  const [at, setAt] = useState(0);
  const shown = open ? matchOptions(options, typed) : [];
  const current = options.find((o) => o.value === value);

  useEffect(() => {
    if (open) document.getElementById(`${id}-${at}`)?.scrollIntoView({ block: "nearest" });
  }, [open, at, id]);

  const pick = (o: Option | undefined) => {
    if (!o) return;
    panel.current?.hidePopover();
    if (o.value !== value) onChange(o.value);
  };
  const onKey = (e: KeyboardEvent) => {
    const last = shown.length - 1;
    const to = { ArrowDown: at >= last ? 0 : at + 1, ArrowUp: at <= 0 ? last : at - 1 }[e.key];
    if (to !== undefined) { e.preventDefault(); setAt(Math.max(0, to)); }
    if (e.key === "Enter") { e.preventDefault(); pick(shown[at]); }
    if (e.key === "Tab") panel.current?.hidePopover();
    // Escape closes only this list, not the dialog it may be in.
    if (e.key === "Escape") e.stopPropagation();
  };

  return (
    <>
      <button type="button" className={`dd${active ? " on" : ""}${field ? " dd-field" : ""}`} popoverTarget={`${id}-panel`}
        aria-label={`${label}: ${current?.label ?? "none"}`} aria-haspopup="listbox" aria-expanded={open}>
        {prefix && <span className="dd-prefix">{prefix}</span>}
        {current?.color && <i className="swatch" style={{ background: current.color }} />}
        <span className="clip">{current?.label ?? "Choose…"}</span>
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
      </button>
      <div ref={panel} id={`${id}-panel`} popover="auto" className="menu dd-panel"
        onBeforeToggle={(e) => {
          // Drawn before it shows, so the first key press already counts.
          setOpen(e.newState === "open");
          if (e.newState !== "open") return;
          setTyped("");
          setAt(Math.max(0, options.findIndex((o) => o.value === value)));
        }}>
        <input ref={focusOnOpen} className="dd-search" placeholder="Search…" value={typed} spellCheck={false} autoComplete="off"
          role="combobox" aria-label={`Search ${label.toLowerCase()}`} aria-expanded={open} aria-autocomplete="list"
          aria-controls={`${id}-list`} aria-activedescendant={shown[at] ? `${id}-${at}` : undefined}
          onChange={(e) => { setTyped(e.target.value); setAt(0); }} onKeyDown={onKey} />
        <div id={`${id}-list`} role="listbox" aria-label={label} className="dd-list">
          {shown.map((o, i) => (
            <div key={o.value} id={`${id}-${i}`} role="option" aria-selected={o.value === value} className={i === at ? "dd-option at" : "dd-option"}
              onPointerMove={() => { if (i !== at) setAt(i); }} onClick={() => pick(o)}>
              <svg className="dd-check" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" aria-hidden="true">
                {o.value === value && <path d="m5 12.5 4.5 4.5L19 7.5" />}
              </svg>
              {o.color && <i className="swatch" style={{ background: o.color }} />}
              <span className="clip">{o.label}</span>
              {o.hint && <span className="count">{o.hint}</span>}
            </div>
          ))}
          {open && shown.length === 0 && <p className="dd-none">Nothing matches “{typed}”.</p>}
        </div>
      </div>
    </>
  );
}

// The real `autofocus` attribute (React's autoFocus only focuses on mount):
// the browser then moves focus here in the same step that opens the panel.
function focusOnOpen(el: HTMLInputElement | null) {
  el?.setAttribute("autofocus", "");
}
