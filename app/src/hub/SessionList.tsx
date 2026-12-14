import { relativeTime } from "../api";
import { Badges } from "./Badges";
import { statusLabel, type HubRow } from "./model";

type Props = {
  title: string;
  rows: HubRow[];
  // Search results: the matching text under each title.
  snippets?: Map<string, string>;
  selected: string | null;
  onSelect: (id: string) => void;
  loading: boolean;
};

export function SessionList({ title, rows, snippets, selected, onSelect, loading }: Props) {
  return (
    <main className="listpane">
      <div className="listhead">
        <h1>{title}</h1>
        <span className="meta">{rows.length} {rows.length === 1 ? "session" : "sessions"}</span>
      </div>
      <div className="rows">
        {loading && <p className="empty">{snippets ? "Searching…" : "Looking for Claude Code sessions…"}</p>}
        {!loading && rows.length === 0 && <p className="empty">{snippets ? "No matches." : "No sessions here."}</p>}
        {rows.map((s) => (
          <button key={s.id} className={s.id === selected ? "row sel" : "row"} onClick={() => onSelect(s.id)}>
            <span className={`dot ${s.status}`} aria-hidden="true" />
            <span className="row-main">
              <span className={`row-title ${s.status}`}>{s.title}</span>
              <span className="meta">{s.project} · {relativeTime(s.lastActivity)} · {statusLabel(s.status)}</span>
              {snippets?.get(s.id) && <span className="snippet">{snippets.get(s.id)}</span>}
            </span>
            <Badges orgIds={s.orgIds} />
          </button>
        ))}
      </div>
    </main>
  );
}
