import { Fragment, type ReactNode } from "react";
import { relativeTime } from "../api";
import { Badges } from "./Badges";
import { NewSessionBar } from "./NewSessionBar";
import { dateTime, groupByDate, rowDate, statusLabel, type HubRow, type SortBy } from "./model";

const DAY = 86_400_000;

type Props = {
  title: string;
  actions?: ReactNode;
  rows: HubRow[];
  // The date shown on each row and used for the date headings.
  by: SortBy;
  // Search results: the matching text under each title.
  snippets?: Map<string, string>;
  // The session shown in the detail pane, and the ones ticked for bulk actions.
  current: string | null;
  checked: Set<string>;
  onCheck: (ids: string[], on: boolean, range?: boolean) => void;
  onClick: (id: string, mode: "single" | "toggle" | "range") => void;
  onDragStart: (e: React.PointerEvent, ids: string[]) => void;
  loading: boolean;
  bar?: ReactNode;
  tools?: ReactNode;
};

export function SessionList({ title, actions, rows, by, snippets, current, checked, onCheck, onClick, onDragStart, loading, bar, tools }: Props) {
  // Search results stay in best-match order, so they get no date headings.
  const groups = snippets ? [{ label: "", rows }] : groupByDate(rows, by);
  return (
    <main className="listpane">
      <NewSessionBar />
      <div className="listhead">
        <span className="headtick">
          <TickAll label="Select all sessions in this list" rows={rows} checked={checked} onCheck={onCheck} />
          <h1>{title}</h1>
        </span>
        <span className="row-line">
          {actions}
          <span className="meta">{rows.length} {rows.length === 1 ? "session" : "sessions"}</span>
        </span>
      </div>
      {tools}
      <div className="rows">
        {loading && <p className="empty">{snippets ? "Searching…" : "Looking for Claude Code sessions…"}</p>}
        {!loading && rows.length === 0 && <p className="empty">{snippets ? "No matches." : "No sessions here."}</p>}
        {groups.map((g) => (
          <Fragment key={g.label}>
            {g.label && <h2 className="datehead"><TickAll label={`Select all from ${g.label}`} rows={g.rows} checked={checked} onCheck={onCheck} />{g.label}<span className="count">{g.rows.length}</span></h2>}
            {g.rows.map((s) => (
              <div key={s.id} className={`row${s.id === current ? " sel" : ""}${checked.has(s.id) ? " ticked" : ""}`}
                onPointerDown={(e) => { if (!(e.target as Element).closest("input")) onDragStart(e, checked.has(s.id) ? [...checked] : [s.id]); }}>
                <label className="tick">
                  <input type="checkbox" aria-label={`Select ${s.title}`} checked={checked.has(s.id)}
                    onChange={(e) => onCheck([s.id], e.target.checked, (e.nativeEvent as MouseEvent).shiftKey)} />
                </label>
                <button type="button" className="row-open" onClick={(e) => onClick(s.id, e.shiftKey ? "range" : e.ctrlKey || e.metaKey ? "toggle" : "single")}>
                  <span className={`dot ${s.status}`} aria-hidden="true" />
                  <span className="row-main">
                    <span className={`row-title ${s.status}`}>{s.title}</span>
                    <span className="meta">{[s.project, recent(rowDate(s, by)), statusLabel(s.status), s.pinned && "Pinned"].filter(Boolean).join(" · ")}</span>
                    {snippets?.get(s.id) && <span className="snippet">{snippets.get(s.id)}</span>}
                  </span>
                  {s.background > 0 && (
                    <span className="bgmark" title={`${s.background} background ${s.background === 1 ? "task" : "tasks"} still running`}>
                      <i className="spin" aria-hidden="true" />{s.background}
                    </span>
                  )}
                  <time className="row-date" dateTime={rowDate(s, by) ?? undefined}
                    title={`Last updated ${dateTime(s.lastActivity) || "unknown"}\nCreated ${dateTime(s.startedAt) || "unknown"}`}>{dateTime(rowDate(s, by))}</time>
                  <Badges orgIds={s.orgIds} />
                </button>
              </div>
            ))}
          </Fragment>
        ))}
      </div>
      {bar}
    </main>
  );
}

// "5 min ago" within a day; older rows already show their date.
function recent(iso: string | null): string {
  return iso && Date.now() - new Date(iso).getTime() < DAY ? relativeTime(iso) : "";
}

// Ticks or clears a whole group; half-filled when only some are ticked.
function TickAll({ label, rows, checked, onCheck }: { label: string; rows: HubRow[]; checked: Set<string>; onCheck: Props["onCheck"] }) {
  const n = rows.filter((r) => checked.has(r.id)).length;
  const all = rows.length > 0 && n === rows.length;
  return (
    <label className="tick" title={label}>
      <input type="checkbox" aria-label={label} disabled={rows.length === 0} checked={all}
        ref={(el) => { if (el) el.indeterminate = n > 0 && !all; }}
        onChange={() => onCheck(rows.map((r) => r.id), !all)} />
    </label>
  );
}
