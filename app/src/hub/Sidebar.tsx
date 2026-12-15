import { useState } from "react";
import { api, type Group } from "../api";
import { FILTERS, GROUP_COLORS, type Filter } from "./model";
import { AccountSwitch } from "../accounts/AccountSwitch";
import { useAccounts } from "../accounts/context";
import { useTerm } from "../term/context";
import { barTone } from "../usage/format";
import { useLive } from "../usage/useLive";

type Props = {
  filter: Filter;
  counts: Record<Filter, number>;
  onFilter: (f: Filter) => void;
  groups: Group[];
  groupId: number | null;
  onGroup: (id: number | null) => void;
  onGroupsChanged: () => void;
  projects: { project: string; count: number }[];
  // The group a dragged row is over.
  dropGroup: number | null;
  project: string | null;
  onProject: (p: string | null) => void;
};

export function Sidebar(p: Props) {
  // Hidden appears only when something is hidden, so it never shows as an empty filter.
  const shown = FILTERS.filter((f) => f.id !== "hidden" || p.counts.hidden > 0);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const [allProjects, setAllProjects] = useState(false);
  // The 5 most recent projects, plus the selected one if it is further down.
  const RECENT = 5;
  const projectsShown = allProjects
    ? p.projects
    : p.projects.filter((x, i) => i < RECENT || x.project === p.project);

  const create = async () => {
    try {
      await api.createGroup(name, GROUP_COLORS[p.groups.length % GROUP_COLORS.length]);
      setName("");
      setAdding(false);
      setError("");
      p.onGroupsChanged();
    } catch (e) {
      setError(String(e));
    }
  };

  const term = useTerm();
  const { accounts, byOrg } = useAccounts();
  const current = accounts.find((a) => a.is_default);
  const usage = useLive(() => api.accountUsage(), []) ?? [];
  return (
    <aside className="sidebar">
      <section className="side-section" aria-label="Accounts">
        <div className="cap">New sessions use</div>
        <AccountSwitch onAdd={term.addAccount} />
        {current && <div className="meta hint-text">New sessions start in {current.name}. Running sessions keep their account.</div>}
      </section>
      {usage.length > 0 && (
        <section className="side-section plan" aria-label="Plan usage">
          <div className="cap">Plan usage · 5h / weekly</div>
          {usage.map((u) => <PlanLine key={u.org} name={byOrg(u.org)?.name ?? u.org.slice(0, 4)} color={byOrg(u.org)?.color} five={u.five_hour?.pct ?? null} week={u.seven_day?.pct ?? null} />)}
        </section>
      )}
      <nav className="filters" aria-label="Filters">
        {shown.map((f) => (
          <button key={f.id} className={p.filter === f.id && p.groupId === null && (p.project === null || f.id !== "all") ? "filter on" : "filter"} onClick={() => p.onFilter(f.id)}>
            <span>{f.label}</span>
            <span className={f.id === "unread" && p.counts.unread ? "count hot" : "count"}>{p.counts[f.id]}</span>
          </button>
        ))}
      </nav>

      <section className="side-section" aria-label="Groups">
        <div className="row-line">
          <span className="cap">Groups</span>
          <button className="icon-mini" aria-label="New group" onClick={() => { setAdding(!adding); setError(""); }}>+</button>
        </div>
        {adding && (
          <input
            className="field"
            autoFocus
            placeholder="Group name, then Enter"
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && name.trim()) create(); if (e.key === "Escape") setAdding(false); }}
          />
        )}
        {error && <span className="error">{error}</span>}
        {p.groups.map((g) => (
          <button
            key={g.id}
            data-group-id={g.id}
            className={`side-item${p.groupId === g.id ? " on" : ""}${p.dropGroup === g.id ? " drop" : ""}`}
            onClick={() => p.onGroup(p.groupId === g.id ? null : g.id)}
          >
            <span><i className="swatch" style={{ background: g.color }} />{g.name}</span>
            <span className="count">{g.count}</span>
          </button>
        ))}
        <div className="meta hint">Drag sessions here. A session can be in several groups.</div>
      </section>

      {p.projects.length > 0 && (
        <section className="side-section" aria-label="Projects">
          <div className="cap">Recent projects</div>
          {projectsShown.map((x) => (
            <button
              key={x.project}
              className={p.project === x.project ? "side-item on" : "side-item"}
              onClick={() => p.onProject(p.project === x.project ? null : x.project)}
            >
              <span>{x.project}</span>
              <span className="count">{x.count}</span>
            </button>
          ))}
          {p.projects.length > RECENT && (
            <button className="linkish more" onClick={() => setAllProjects(!allProjects)}>
              {allProjects ? "Show fewer" : `Show all ${p.projects.length} projects`}
            </button>
          )}
        </section>
      )}
    </aside>
  );
}

// One account's plan usage: both limits as numbers, the 5-hour one as a bar.
function PlanLine({ name, color, five, week }: { name: string; color?: string; five: number | null; week: number | null }) {
  const pct = (n: number | null) => <span className={n === null ? "meta" : `pct-${barTone(n)}`}>{n === null ? "–" : `${n}%`}</span>;
  return (
    <div className="planline" title={`${name}: 5-hour ${five === null ? "unknown" : `${five}%`}, weekly ${week === null ? "unknown" : `${week}%`}`}>
      <div className="row-line"><span style={{ color }}>{name}</span><span>{pct(five)} · {pct(week)}</span></div>
      <div className="track"><div className="fill" style={{ width: `${five ?? 0}%`, background: color }} /></div>
    </div>
  );
}
