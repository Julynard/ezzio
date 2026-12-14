import type { ReactNode } from "react";
import { relativeTime } from "../api";
import { Badges } from "./Badges";
import { statusLabel, type HubRow } from "./model";

type Props = {
  title: string;
  actions?: ReactNode;
  rows: HubRow[];
  // Search results: the matching text under each title.
  snippets?: Map<string, string>;
  selected: string[];
  onClick: (id: string, mode: "single" | "toggle" | "range") => void;
  onDragStart: (e: React.PointerEvent, ids: string[]) => void;
  loading: boolean;
  bar?: ReactNode;
};

export function SessionList({ title, actions, rows, snippets, selected, onClick, onDragStart, loading, bar }: Props) {
  return (
    <main className="listpane">
      <div className="listhead">
        <h1>{title}</h1>
        <span className="row-line">
          {actions}
          <span className="meta">{rows.length} {rows.length === 1 ? "session" : "sessions"}</span>
        </span>
      </div>
      {bar}
      <div className="rows">
        {loading && <p className="empty">{snippets ? "Searching…" : "Looking for Claude Code sessions…"}</p>}
        {!loading && rows.length === 0 && <p className="empty">{snippets ? "No matches." : "No sessions here."}</p>}
        {rows.map((s) => (
          <button
            key={s.id}
            className={selected.includes(s.id) ? "row sel" : "row"}
            onPointerDown={(e) => onDragStart(e, selected.includes(s.id) ? selected : [s.id])}
            onClick={(e) => onClick(s.id, e.shiftKey ? "range" : e.ctrlKey || e.metaKey ? "toggle" : "single")}
          >
            <span className={`dot ${s.status}`} aria-hidden="true" />
            <span className="row-main">
              <span className={`row-title ${s.status}`}>{s.pinned && <span className="pin" title="Pinned">● </span>}{s.title}</span>
              <span className="meta">{s.project} · {relativeTime(s.lastActivity)} · {statusLabel(s.status)}</span>
              {snippets?.get(s.id) && <span className="snippet">{snippets.get(s.id)}</span>}
            </span>
            {s.background > 0 && (
              <span className="bgmark" title={`${s.background} background ${s.background === 1 ? "task" : "tasks"} still running`}>
                <i className="spin" aria-hidden="true" />{s.background}
              </span>
            )}
            <Badges orgIds={s.orgIds} />
          </button>
        ))}
      </div>
    </main>
  );
}
