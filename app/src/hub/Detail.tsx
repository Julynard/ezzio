import { useEffect, useState } from "react";
import { api, relativeTime, type HistoryPrompt } from "../api";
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
      {row.status === "gone" && <GoneCard id={row.id} />}
      {row.status === "unread" && (
        <div className="actions">
          <button className="btn" onClick={() => api.markRead(row.id)}>Mark read</button>
        </div>
      )}
    </section>
  );
}

function GoneCard({ id }: { id: string }) {
  const [prompts, setPrompts] = useState<HistoryPrompt[] | null>(null);
  useEffect(() => {
    setPrompts(null);
    api.sessionHistory(id).then(setPrompts, () => setPrompts([]));
  }, [id]);
  return (
    <>
      <div className="card">
        <strong>Transcript deleted by Claude Code</strong>
        <span className="meta">
          Claude Code removes transcripts after 30 days. Your prompts were kept in history.jsonl, so they still show
          here. Raise cleanupPeriodDays to keep full transcripts.
        </span>
      </div>
      <div className="cap">Your prompts</div>
      {prompts === null && <span className="meta">Loading…</span>}
      {prompts?.map((p, i) => (
        <div key={i} className="card">
          <span className="meta">{new Date(p.at).toLocaleString()}</span>
          <span className="prompt-text">{p.text}</span>
        </div>
      ))}
    </>
  );
}
