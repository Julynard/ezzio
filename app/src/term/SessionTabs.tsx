import { useEffect, useRef, useState } from "react";
import { api, type Project } from "../api";
import { useAccounts } from "../accounts/context";
import { shortPath } from "../projects/model";
import type { View } from "../App";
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
};

// Inside Sessions (mockup SessionTabs.html): the session list, then one tab
// per open session, like Windows Terminal; + starts one, ⌄ offers accounts
// and recent projects.
export function SessionTabs({ tabs, view, waiting, onView, onClose, onNew, onOpen }: Props) {
  const [menu, setMenu] = useState(false);
  return (
    <div className="sesstabs" role="tablist" aria-label="Open sessions">
      <button role="tab" aria-selected={view === "sessions"} className={view === "sessions" ? "stab on" : "stab"} onClick={() => onView("sessions")} title="All sessions">
        <span aria-hidden="true">☰</span><span className="stab-t">All sessions</span>
      </button>
      {tabs.map((t) => {
        const state = !t.alive ? "done" : t.sessionId && waiting.has(t.sessionId) ? "wait" : "run";
        return (
          <span key={t.id} role="tab" aria-selected={view === t.id} className={view === t.id ? "stab on" : "stab"} title={t.title}>
            <button className="stab-open" onClick={() => onView(t.id)}>
              <i className={`sdot ${state}`} aria-label={state === "wait" ? "Waiting for you" : state === "run" ? "Running" : "Ended"} />
              <span className="stab-t">{t.title}</span>
              {t.skip && <span className="skipmark" title="Started with --dangerously-skip-permissions">skip</span>}
            </button>
            <button className="stab-x" aria-label={`Close ${t.title}`} onClick={() => onClose(t.id)}>✕</button>
          </span>
        );
      })}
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
    go({ kind: "New", config_dir: (org && accounts.find((a) => a.org === org)?.login_dir) || p.config_dir, cwd: p.path });
  };
  return (
    <div className="stab-menu" ref={box} role="menu">
      <button role="menuitem" onClick={() => { onClose(); onNew(); }}>New session…</button>
      {accounts.filter((a) => a.login_dir).map((a) => (
        <button role="menuitem" key={a.org} onClick={() => go({ kind: "New", config_dir: a.login_dir!, cwd: null })}>
          <span>New session as <span className="acctchip" style={{ color: a.color }}>{a.name}</span></span><span className="meta">home folder</span>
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
