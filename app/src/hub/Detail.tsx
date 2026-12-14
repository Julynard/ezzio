import { api, relativeTime } from "../api";
import { orgBadge, statusLabel, type HubRow } from "./model";

export function Detail({ row, prompts }: { row: HubRow | null; prompts: number | null }) {
  if (!row) return <section className="detail"><p className="meta">Pick a session to see it here.</p></section>;
  return (
    <section className="detail" aria-label="Session detail">
      <div className="chips">
        {row.orgIds.map((o) => {
          const b = orgBadge(o);
          return <span key={o} className="chip" style={{ color: b.fg, background: b.bg, borderColor: b.border }}>Account {b.label}</span>;
        })}
        <span className={`status ${row.status}`}>{statusLabel(row.status)}</span>
      </div>
      <h2>{row.title}</h2>
      <div className="meta">
        {row.project} · {relativeTime(row.lastActivity)}
        {prompts !== null && ` · ${prompts} ${prompts === 1 ? "turn" : "turns"}`}
      </div>
      {row.status === "unread" && (
        <div className="actions">
          <button className="btn" onClick={() => api.markRead(row.id)}>Mark read</button>
        </div>
      )}
    </section>
  );
}
