import { useEffect, useRef, useState } from "react";
import { api, type Project } from "../api";
import { ink } from "../theme/store";
import { useAccounts } from "../accounts/context";
import { projectSessionDir } from "../accounts/model";
import { shortPath } from "../projects/model";
import type { View } from "../App";
import { useBusyTabs, useTermTitles } from "./host";
import type { Tab, TabTarget } from "./tabs";

type Props = {
  tabs: Tab[];
  view: View;
  /** Sessions whose turn finished and wait for the person. */
  waiting: Set<string>;
  onView: (v: View) => void;
  onClose: (id: number) => void;
  onNew: () => void;
  onOpen: (t: TabTarget) => void;
  /** Show a tab in its own window, at screen point x, y. */
  onPopout: (id: number, x: number, y: number) => void;
};

// A tab dragged this far away from the strip opens in its own window.
const TEAR = 60;

// Inside Sessions (mockup SessionTabs.html): the session list, then one tab
// per open session, like Windows Terminal; + starts one, ⌄ offers accounts
// and recent projects.
export function SessionTabs({ tabs, view, waiting, onView, onClose, onNew, onOpen, onPopout }: Props) {
  const [menu, setMenu] = useState(false);
  const busy = useBusyTabs();
  const named = useTermTitles();
  const strip = useRef<HTMLDivElement>(null);
  // Drag a tab out of the strip, like Windows Terminal, to give it a window.
  const [drag, setDrag] = useState<{ id: number; x: number; y: number; out: boolean } | null>(null);
  const down = (id: number) => (e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0 || (e.target as Element).closest(".stab-x")) return;
    const sx = e.clientX, sy = e.clientY;
    let moved = false;
    const el = e.currentTarget;
    const pid = e.pointerId;
    const away = (ev: PointerEvent) => {
      const r = strip.current?.getBoundingClientRect();
      return !!r && (ev.clientY < r.top - TEAR || ev.clientY > r.bottom + TEAR || ev.clientX < 0 || ev.clientX > window.innerWidth);
    };
    const move = (ev: PointerEvent) => {
      if (!moved && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 6) return;
      // Only a real drag takes the pointer: taking it on press would swallow
      // the click that switches tabs.
      if (!moved) el.setPointerCapture(pid);
      moved = true;
      setDrag({ id, x: ev.clientX, y: ev.clientY, out: away(ev) });
    };
    const up = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      setDrag(null);
      if (moved && ev.type === "pointerup" && away(ev)) onPopout(id, Math.max(0, ev.screenX - 120), Math.max(0, ev.screenY - 20));
    };
    // On the window: the pointer leaves the tab before it counts as a drag.
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  };
  return (
    <div className="sesstabs" role="tablist" aria-label="Open sessions" ref={strip}>
      <button role="tab" aria-selected={view === "sessions"} className={view === "sessions" ? "stab on" : "stab"} onClick={() => onView("sessions")} title="All sessions">
        <span aria-hidden="true">☰</span><span className="stab-t">All sessions</span>
      </button>
      {tabs.map((t) => {
        const title = named.get(t.id) ?? t.title;
        const state = !t.alive ? "done" : t.sessionId && waiting.has(t.sessionId) ? "wait" : busy.has(t.id) ? "busy" : "run";
        return (
          <span key={t.id} role="tab" aria-selected={view === t.id} className={`stab${view === t.id ? " on" : ""}${drag?.id === t.id ? " dragging" : ""}`}
            title={`${title}${title !== t.title ? `\n${t.title}` : ""}\nDrag it out of the strip to open it in its own window.`} onPointerDown={down(t.id)}>
            <button className="stab-open" onClick={() => onView(t.id)}>
              {state === "busy"
                ? <i className="sdots" aria-label="Working"><b /><b /><b /></i>
                : <i className={`sdot ${state}`} aria-label={state === "wait" ? "Waiting for you" : state === "run" ? "Idle" : "Ended"} />}
              <span className="stab-t">{title}</span>
              {t.skip && <span className="skipmark" title="Started with --dangerously-skip-permissions">skip</span>}
            </button>
            <button className="stab-x" aria-label={`Close ${t.title}`} onClick={() => onClose(t.id)}>✕</button>
          </span>
        );
      })}
      {drag && (
        <span className={drag.out ? "stab-ghost out" : "stab-ghost"} style={{ left: drag.x + 12, top: drag.y + 12 }}>
          {drag.out ? "Release to open in its own window" : named.get(drag.id) ?? tabs.find((t) => t.id === drag.id)?.title}
        </span>
      )}
      <button className="stab-sq" aria-label="New session" title="New session" onClick={onNew}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
      </button>
      <span className="stab-more">
        <button className="stab-sq" aria-label="More ways to start a session" aria-expanded={menu} onClick={() => setMenu(!menu)}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
        </button>
        {menu && <StartMenu onClose={() => setMenu(false)} onNew={onNew} onOpen={onOpen} />}
      </span>
    </div>
  );
}

function StartMenu({ onClose, onNew, onOpen }: { onClose: () => void; onNew: () => void; onOpen: (t: TabTarget) => void }) {
  const { accounts } = useAccounts();
  const [recent, setRecent] = useState<Project[]>([]);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    api.listProjects().then((l) => setRecent(l.projects.filter((p) => p.exists).slice(0, 5)), () => {});
    const away = (e: PointerEvent) => { if (box.current && !box.current.parentElement?.contains(e.target as Node)) onClose(); };
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("pointerdown", away);
    window.addEventListener("keydown", esc);
    return () => { window.removeEventListener("pointerdown", away); window.removeEventListener("keydown", esc); };
  }, []);
  const go = (t: TabTarget) => { onClose(); onOpen(t); };
  const inProject = async (p: Project) => {
    const org = await api.accountForFolder(p.path).catch(() => null);
    go({ kind: "New", config_dir: projectSessionDir(accounts, org, p.config_dir), cwd: p.path });
  };
  return (
    <div className="stab-menu" ref={box} role="menu">
      <button role="menuitem" onClick={() => { onClose(); onNew(); }}>New session…</button>
      {accounts.filter((a) => a.login_dir).map((a) => (
        <button role="menuitem" key={a.org} onClick={() => go({ kind: "New", config_dir: a.login_dir!, cwd: null })}>
          <span>New session as <span className="acctchip" style={{ color: ink(a.color) }}>{a.name}</span></span><span className="meta">home folder</span>
        </button>
      ))}
      {recent.length > 0 && <><hr /><span className="cap">Recent projects</span></>}
      {recent.map((p) => (
        <button role="menuitem" key={`${p.place}\n${p.path}`} onClick={() => inProject(p)}>
          <span className="stab-menu-name">{p.name}</span><span className="mono meta stab-menu-path">{shortPath(p.path)}</span>
        </button>
      ))}
    </div>
  );
}
