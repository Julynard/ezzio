import { Fragment, memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { relativeTime } from "../api";
import { Badges } from "./Badges";
import { NewSessionBar } from "./NewSessionBar";
import { dateTime, groupByDate, rowDate, statusLabel, type HubRow, type SortBy } from "./model";

const DAY = 86_400_000;
const FIRST = 60;
const BATCH = 120;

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
  /** Shown instead of the list when it is empty and not searching. */
  empty?: ReactNode;
};

export function SessionList({ title, actions, rows, by, snippets, current, checked, onCheck, onClick, onDragStart, loading, bar, tools, empty }: Props) {
  // Search results stay in best-match order, so they get no date headings.
  const groups = useMemo(() => (snippets ? [{ label: "", rows }] : groupByDate(rows, by)), [rows, by, snippets]);
  // A new list shows its first rows at once and the rest a batch at a time,
  // so the screen answers before hundreds of rows are drawn.
  const [limit, setLimit] = useState(FIRST);
  useEffect(() => {
    setLimit(FIRST);
    let n = FIRST;
    let t = 0;
    const more = () => {
      n += BATCH;
      setLimit(n);
      if (n < rows.length) t = window.setTimeout(more, 16);
    };
    if (rows.length > FIRST) t = window.setTimeout(more, 16);
    return () => window.clearTimeout(t);
  }, [rows]);
  let shown = 0;
  // Rows get handlers that never change, so a click redraws only the rows
  // whose selection or tick changed, not all of them.
  const live = useRef({ checked, onCheck, onClick, onDragStart });
  live.current = { checked, onCheck, onClick, onDragStart };
  const check = useCallback((id: string, on: boolean, range: boolean) => live.current.onCheck([id], on, range), []);
  const open = useCallback((id: string, mode: "single" | "toggle" | "range") => live.current.onClick(id, mode), []);
  const drag = useCallback((e: React.PointerEvent, id: string) => {
    const c = live.current.checked;
    live.current.onDragStart(e, c.has(id) ? [...c] : [id]);
  }, []);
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
        {!loading && rows.length === 0 && (snippets ? <p className="empty">No matches.</p> : empty ?? <p className="empty">No sessions match these filters.</p>)}
        {groups.map((g) => (
          <Fragment key={g.label}>
            {g.label && <h2 className="datehead"><TickAll label={`Select all from ${g.label}`} rows={g.rows} checked={checked} onCheck={onCheck} />{g.label}<span className="count">{g.rows.length}</span></h2>}
            {g.rows.map((s) => shown++ >= limit ? null : (
              <Row key={s.id} s={s} by={by} sel={s.id === current} ticked={checked.has(s.id)} snippet={snippets?.get(s.id)} onCheck={check} onOpen={open} onDrag={drag} />
            ))}
          </Fragment>
        ))}
      </div>
      {bar}
    </main>
  );
}

type RowProps = {
  s: HubRow;
  by: SortBy;
  sel: boolean;
  ticked: boolean;
  snippet: string | undefined;
  onCheck: (id: string, on: boolean, range: boolean) => void;
  onOpen: (id: string, mode: "single" | "toggle" | "range") => void;
  onDrag: (e: React.PointerEvent, id: string) => void;
};

const Row = memo(function Row({ s, by, sel, ticked, snippet, onCheck, onOpen, onDrag }: RowProps) {
  return (
    <div className={`row${sel ? " sel" : ""}${ticked ? " ticked" : ""}`}
      onPointerDown={(e) => { if (!(e.target as Element).closest("input")) onDrag(e, s.id); }}>
      <label className="tick">
        <input type="checkbox" aria-label={`Select ${s.title}`} checked={ticked}
          onChange={(e) => onCheck(s.id, e.target.checked, (e.nativeEvent as MouseEvent).shiftKey)} />
      </label>
      <button type="button" className="row-open" onClick={(e) => onOpen(s.id, e.shiftKey ? "range" : e.ctrlKey || e.metaKey ? "toggle" : "single")}>
        <span className={`dot ${s.status}`} aria-hidden="true" />
        <span className="row-main">
          <span className={`row-title ${s.status}`}>{s.title}</span>
          <span className="meta">{[s.project, recent(rowDate(s, by)), statusLabel(s.status), s.pinned && "Pinned"].filter(Boolean).join(" · ")}</span>
          {snippet && <span className="snippet">{snippet}</span>}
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
  );
});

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
