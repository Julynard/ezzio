import { useEffect, useRef, useState } from "react";
import { notify } from "../ui/notify";
import { findThemes, isThemeKey, step } from "./pick";
import { choose, themeNow, tryOut, useTheme } from "./store";
import { byId, THEMES } from "./themes";

// Ctrl+Alt+T, like VS Code's theme list: moving through it shows each theme,
// Enter keeps it, Esc goes back.
export function QuickSwitch() {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    // Before the terminal sees the key: it would send it to Claude Code.
    const key = (e: KeyboardEvent) => {
      if (!isThemeKey(e)) return;
      e.preventDefault();
      e.stopPropagation();
      setOpen(true);
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, []);
  return open ? <Picker onClose={() => setOpen(false)} /> : null;
}

function Picker({ onClose }: { onClose: () => void }) {
  const { theme } = useTheme();
  const [before] = useState(() => themeNow().theme.id);
  const [query, setQuery] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const [focused] = useState(() => document.activeElement as HTMLElement | null);
  const found = findThemes(THEMES, query);

  const leave = () => { onClose(); focused?.focus?.(); };
  const back = () => { tryOut(null); leave(); };
  const keep = (id: string) => {
    const t = byId(id);
    if (!t) return;
    const { choice } = themeNow();
    if (id === before) tryOut(null);
    else {
      choose({ ...choice, mode: "one", one: id });
      notify(choice.mode === "match" ? `${t.name} is in use. Ezzio no longer follows the Windows setting.` : `${t.name} is in use.`, "ok", { label: "Undo", run: () => choose(choice) });
    }
    leave();
  };
  useEffect(() => {
    const away = (e: PointerEvent) => { if (!box.current?.contains(e.target as Node)) back(); };
    window.addEventListener("pointerdown", away);
    return () => window.removeEventListener("pointerdown", away);
  }, []);
  // However it closes, a theme that was only tried doesn't stay.
  useEffect(() => () => tryOut(null), []);
  useEffect(() => { box.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [theme.id]);

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); tryOut(step(found, theme.id, e.key === "ArrowDown" ? 1 : -1)); }
    else if (e.key === "Enter") { e.preventDefault(); if (found.some((t) => t.id === theme.id)) keep(theme.id); }
    else if (e.key === "Escape") { e.preventDefault(); back(); }
    else if (e.key === "Tab") e.preventDefault();
    e.stopPropagation();
  };
  const type = (q: string) => {
    setQuery(q);
    const hit = findThemes(THEMES, q);
    if (hit.length > 0 && !hit.some((t) => t.id === theme.id)) tryOut(hit[0].id);
  };
  return (
    <div className="themepick" ref={box} role="dialog" aria-label="Color theme">
      <label>Color theme
        <input autoFocus role="combobox" aria-expanded="true" aria-controls="themepick-list" aria-activedescendant={`theme-${theme.id}`}
          placeholder="Type a name, or use the arrow keys" value={query} onChange={(e) => type(e.target.value)} onKeyDown={onKey} />
      </label>
      <div className="themepick-list" id="themepick-list" role="listbox" aria-label="Themes">
        {found.map((t) => (
          <div key={t.id} id={`theme-${t.id}`} className="themepick-row" role="option" aria-selected={t.id === theme.id}
            onPointerMove={() => { if (themeNow().theme.id !== t.id) tryOut(t.id); }} onClick={() => keep(t.id)}>
            <span className="themebars" aria-hidden="true">{[t.colors.bg, t.colors.sel, t.colors.primary, t.colors.blue].map((c, i) => <i key={i} style={{ background: c }} />)}</span>
            <b>{t.name}</b>
            <span className="meta">{t.id === before ? "In use now" : t.kind === "light" ? "Light" : "Dark"}</span>
          </div>
        ))}
        {found.length === 0 && <span className="meta">No theme has that name.</span>}
      </div>
      <div className="themepick-keys"><span>↑ ↓ to preview</span><span>Enter to keep</span><span>Esc to go back</span></div>
    </div>
  );
}
