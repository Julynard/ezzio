import { useEffect, useState } from "react";
import { api, relativeTime, type HistoryPrompt, type SessionDetail, type Turn } from "../api";
import { TurnView } from "./Transcript";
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
      {row.status === "gone" ? <GoneCard id={row.id} /> : <TranscriptPane id={row.id} version={row.lastActivity} />}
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

function TranscriptPane({ id, version }: { id: string; version: string | null }) {
  const [detail, setDetail] = useState<SessionDetail | null>(null);
  const [error, setError] = useState("");
  const [all, setAll] = useState(false);
  const [panel, setPanel] = useState(false);

  useEffect(() => { setAll(false); setPanel(false); setDetail(null); }, [id]);
  useEffect(() => {
    let live = true;
    setError("");
    api.getSession(id).then((d) => live && setDetail(d), (e) => live && setError(String(e)));
    return () => { live = false; };
  }, [id, version]);

  if (error) return <p className="meta">Couldn't read this transcript: {error}</p>;
  if (!detail) return <p className="meta">Reading transcript…</p>;
  if (panel) return <SubagentPanel id={id} detail={detail} onClose={() => setPanel(false)} />;
  const turns = detail.turns;
  const shown = all ? turns : turns.slice(-1);
  const openPanel = detail.subagents.length ? () => setPanel(true) : undefined;
  return (
    <>
      {detail.archived && (
        <div className="meta">Kept by Ezzio: Claude Code deleted the original after 30 days.</div>
      )}
      <div className="row-line">
        <span className="cap">{all ? `Transcript · ${turns.length} turns` : "Transcript · latest turn"}</span>
        {turns.length > 1 && (
          <button className="linkish" onClick={() => setAll(!all)}>{all ? "Latest turn only" : `Show all ${turns.length} turns`}</button>
        )}
      </div>
      {turns.length === 0 && <p className="meta">Nothing to show yet.</p>}
      {shown.map((t, i) => <TurnView key={all ? i : turns.length - 1} turn={t} onSubagents={openPanel} />)}
    </>
  );
}

function SubagentPanel({ id, detail, onClose }: { id: string; detail: SessionDetail; onClose: () => void }) {
  const [open, setOpen] = useState<number | null>(null);
  const [turns, setTurns] = useState<Turn[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    if (open === null) return;
    setTurns(null);
    setError("");
    api.getSubagent(id, open).then(setTurns, (e) => setError(String(e)));
  }, [id, open]);
  return (
    <>
      <div className="row-line">
        <span className="cap">Sub-agent runs · {detail.subagents.length}</span>
        <button className="linkish" onClick={open === null ? onClose : () => setOpen(null)}>
          {open === null ? "Back to transcript" : "All runs"}
        </button>
      </div>
      {open === null &&
        detail.subagents.map((r, i) => (
          <button key={i} className="card as-button" onClick={() => setOpen(i)}>
            <span className="mono">{r.agent_type}</span>
            <span>{r.description || "No description"}</span>
          </button>
        ))}
      {open !== null && error && <p className="meta">Couldn't read this run: {error}</p>}
      {open !== null && !error && !turns && <p className="meta">Reading…</p>}
      {open !== null && turns?.map((t, i) => <TurnView key={i} turn={t} />)}
    </>
  );
}
