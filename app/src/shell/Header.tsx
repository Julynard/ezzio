import { useEffect, useState, type RefObject } from "react";
import { api, onLiveChanged } from "../api";
import { useLive } from "../usage/useLive";
import { useAccounts } from "../accounts/context";
import type { View } from "../App";
import type { Tab } from "../term/tabs";

export function Bell({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 256 256" aria-hidden="true">
      <path d="M38 182a90 90 0 0 1 180 0z" fill="#E6E8EC" />
      <rect x="116" y="74" width="24" height="26" fill="#E6E8EC" />
      <circle cx="128" cy="58" r="28" fill="#E8964A" />
      <rect x="18" y="194" width="220" height="30" rx="15" fill="#E6E8EC" />
    </svg>
  );
}

// What the search box looks through in each tab: its name and its hint.
const SEARCH: Record<string, [string, string] | undefined> = {
  projects: ["Search projects", "Search projects, remotes, branches"],
  files: ["Search files and links", "Search names, messages, links and text inside photos"],
  skills: ["Search skills", "Search skill names and descriptions"],
};

type Props = {
  view: View;
  onView: (v: View) => void;
  tabs: Tab[];
  /** An open session waits for the person. */
  waiting: boolean;
  query: string;
  onQuery: (q: string) => void;
  searchRef: RefObject<HTMLInputElement | null>;
};

// "Used today": weekly-limit points each account used since midnight.
function UsedToday() {
  const all = useLive(() => api.accountUsage(), []) ?? [];
  const { byOrg } = useAccounts();
  const used = all.filter((a) => a.used_today !== null);
  if (!used.length) return null;
  return (
    <span title="Share of each account's weekly limit used since midnight">
      Used today · {used.map((a, i) => <span key={a.org}>{i ? " · " : ""}<span style={{ color: byOrg(a.org)?.color }}>{byOrg(a.org)?.name ?? a.org.slice(0, 4)}</span> {a.used_today}% of week</span>)}
    </span>
  );
}

function Live() {
  const [live, setLive] = useState(false);
  useEffect(() => {
    api.isLive().then(setLive);
    const sub = onLiveChanged(setLive);
    return () => { sub.then((off) => off()); };
  }, []);
  return (
    <span className="live" title={live ? "Watching your Claude Code folders" : "Can't read a Claude Code folder right now"}>
      <i className={live ? "" : "off"} />{live ? "Live" : "Paused"}
    </span>
  );
}

// "Skip permissions": new tabs start Claude Code with
// --dangerously-skip-permissions. Off by default; turning it on asks first.
// Running tabs keep the mode they started with.
function SkipSwitch() {
  const [on, setOn] = useState<boolean | null>(null);
  const [asking, setAsking] = useState(false);
  useEffect(() => { api.getSkipPermissions().then(setOn); }, []);
  if (on === null) return null;
  const set = async (next: boolean) => {
    setAsking(false);
    await api.setSkipPermissions(next);
    setOn(next);
  };
  return (
    <>
    <button
      role="switch"
      aria-checked={on}
      className={on ? "switch on" : "switch"}
      onClick={() => (on ? set(false) : setAsking(true))}
      title={on
        ? "New tabs start Claude Code with --dangerously-skip-permissions: it runs commands and edits files without asking. Click to turn off."
        : "New tabs ask before Claude runs commands or edits files. Click to skip permission prompts."}
    >
      <i aria-hidden="true" />Skip permissions
    </button>
    {asking && (
      <div className="modal-back" onKeyDown={(e) => { if (e.key === "Escape") setAsking(false); }}>
        <div className="card modal confirm" role="alertdialog" aria-modal="true" aria-label="Skip permissions">
          <h2>Skip permission prompts?</h2>
          <span className="meta">
            Claude will run commands and change or delete files without asking you first. This applies to every new tab
            until you turn it off. Tabs already open don't change.
          </span>
          <div className="actions">
            <button className="btn primary" autoFocus onClick={() => setAsking(false)}>Keep asking</button>
            <button className="btn danger-btn" onClick={() => set(true)}>Skip permissions</button>
          </div>
        </div>
      </div>
    )}
    </>
  );
}

export function Header({ view, onView, query, onQuery, searchRef, tabs, waiting }: Props) {
  return (
    <header className="header">
      <span className="brand"><Bell /> Ezzio</span>
      <nav className="tabs" aria-label="Sections">
        <button className={view === "sessions" || typeof view === "number" ? "tab on" : "tab"} onClick={() => onView("sessions")}>
          Sessions
          {tabs.length > 0 && (
            <span className={waiting ? "count-badge hot" : "count-badge"} title={`${tabs.length} open${waiting ? ", one waiting for you" : ""}`}>{tabs.length}</span>
          )}
        </button>
        <button className={view === "projects" ? "tab on" : "tab"} onClick={() => onView("projects")}>Projects</button>
        <button className={view === "files" ? "tab on" : "tab"} onClick={() => onView("files")}>Files, photos &amp; links</button>
        <button className={view === "skills" ? "tab on" : "tab"} onClick={() => onView("skills")}>Skills</button>
      </nav>
      <label className="search">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#8A919E" strokeWidth="2" aria-hidden="true">
          <circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" />
        </svg>
        <input
          ref={searchRef}
          aria-label={SEARCH[view]?.[0] ?? "Search sessions"}
          placeholder={SEARCH[view]?.[1] ?? "Search sessions, prompts and replies"}
          value={query}
          onChange={(e) => onQuery(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Escape") onQuery(""); }}
        />
        <span className="mono kbd">Ctrl K</span>
      </label>
      <SkipSwitch />
      <span className="hstatus"><UsedToday /><Live /></span>
      <button
        className={view === "settings" ? "icon-btn on" : "icon-btn"}
        aria-label="Settings"
        title="Settings"
        onClick={() => onView(view === "settings" ? "sessions" : "settings")}
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#C9CDD4" strokeWidth="2" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
        </svg>
      </button>
    </header>
  );
}
