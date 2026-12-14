import { useEffect, useState } from "react";
import { api, relativeTime, type BackgroundTask, type Group, type HistoryPrompt, type SessionDetail, type Turn } from "../api";
import { TurnView } from "./Transcript";
import { turnsMatching } from "../term/find";
import { DeleteDialog } from "./DeleteDialog";
import { GroupPicker } from "./GroupPicker";
import { AccountChip } from "./Badges";
import { useAccounts } from "../accounts/context";
import { useTerm } from "../term/context";
import { canOpenInTerminal } from "../term/keys";
import { useLive } from "../usage/useLive";
import { statusLabel, type HubRow } from "./model";

export function Detail({ row, prompts, background, groups, onChanged }: { row: HubRow | null; prompts: number | null; background: BackgroundTask[]; groups: Group[]; onChanged: () => void }) {
  const [renaming, setRenaming] = useState(false);
  useEffect(() => setRenaming(false), [row?.id]);
  if (!row) return <section className="detail"><p className="meta">Pick a session to see it here.</p></section>;
  return (
    <section className="detail" aria-label="Session detail">
      <div className="chips">
        {row.orgIds.map((o) => <AccountChip key={o} org={o} />)}
        <span className={`status ${row.status}`}>{statusLabel(row.status)}</span>
        {row.archived && <span className="pill">Archived</span>}
        {row.hidden && <span className="pill">Hidden</span>}
      </div>
      <Title row={row} editing={renaming} setEditing={setRenaming} onChanged={onChanged} />
      <div className="meta">
        {row.project} · {relativeTime(row.lastActivity)}
        {prompts !== null && ` · ${prompts} ${prompts === 1 ? "turn" : "turns"}`}
      </div>
      <SessionUsageLine id={row.id} />
      <div className="chips">
        {row.groupIds.map((gid) => {
          const g = groups.find((x) => x.id === gid);
          if (!g) return null;
          return (
            <span key={gid} className="chip group-chip" style={{ borderColor: g.color }}>
              <i className="swatch" style={{ background: g.color }} />{g.name}
              <button className="x" aria-label={`Remove from ${g.name}`} onClick={() => api.removeFromGroup(gid, [row.id]).then(onChanged)}>×</button>
            </span>
          );
        })}
        <GroupPicker groups={groups} ids={[row.id]} onDone={onChanged} />
      </div>
      <Actions row={row} onRename={() => setRenaming(true)} onChanged={onChanged} />
      {background.length > 0 && (
        <div className="card">
          <div className="cap">Background · {background.length} still running</div>
          {background.map((b) => (
            <div key={b.tool_use_id} className="row-line">
              <span><i className="spin" aria-hidden="true" /> <span className="pill">{b.kind === "agent" ? "Sub-agent" : "Command"}</span> {b.description}</span>
              <span className="meta">{b.started_at ? `started ${relativeTime(b.started_at)}` : ""}</span>
            </div>
          ))}
        </div>
      )}
      {row.status === "gone" ? <GoneCard id={row.id} /> : <TranscriptPane id={row.id} version={row.lastActivity} />}
    </section>
  );
}

type TitleProps = { row: HubRow; editing: boolean; setEditing: (on: boolean) => void; onChanged: () => void };

function Title({ row, editing, setEditing, onChanged }: TitleProps) {
  const [name, setName] = useState(row.title);
  useEffect(() => setName(row.title), [row.id, row.title, editing]);
  const save = async (value: string | null) => {
    await api.renameSession(row.id, value);
    setEditing(false);
    onChanged();
  };
  if (editing) {
    return (
      <div className="rename">
        <div className="row-line">
          <input className="field grow-field" aria-label="Session name" autoFocus value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter") save(name); if (e.key === "Escape") setEditing(false); }} />
          <button className="btn primary" onClick={() => save(name)}>Save</button>
          <button className="btn" onClick={() => setEditing(false)}>Cancel</button>
        </div>
        <span className="meta">Saved in Ezzio and searchable. The AI title stays as a second line.</span>
        {row.aiTitle && <button className="linkish" onClick={() => save(null)}>Use the AI title again</button>}
      </div>
    );
  }
  return (
    <div>
      <h2>{row.title}</h2>
      {row.aiTitle && <div className="subtitle-line">{row.aiTitle}</div>}
    </div>
  );
}

function Actions({ row, onRename, onChanged }: { row: HubRow; onRename: () => void; onChanged: () => void }) {
  const [copied, setCopied] = useState("");
  const [confirm, setConfirm] = useState(false);
  useEffect(() => setConfirm(false), [row.id]);
  const term = useTerm();
  const { accounts } = useAccounts();
  const run = (f: () => Promise<unknown>) => f().then(onChanged);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(await api.resumeCommand(row.id));
      setCopied("Copied");
    } catch (e) {
      setCopied(String(e));
    }
    setTimeout(() => setCopied(""), 2500);
  };
  return (
    <div className="actions">
      {canOpenInTerminal(row.status, term.openSessions.includes(row.id), !!row.fromArchive) && (
        <button className="btn primary" onClick={() => term.open({ kind: "Resume", session_id: row.id })}>
          {term.openSessions.includes(row.id) ? "Go to its terminal tab" : "Open in Ezzio terminal"}
        </button>
      )}
      {canOpenInTerminal(row.status, term.openSessions.includes(row.id), !!row.fromArchive) &&
        !term.openSessions.includes(row.id) &&
        accounts.filter((a) => a.login_dir && !row.orgIds.includes(a.org)).map((a) => (
          <button key={a.org} className="btn" onClick={() => term.resumeAs(row.id, a.org)}>Resume as {a.name}</button>
        ))}
      {row.status === "running" && !term.openSessions.includes(row.id) && (
        <span className="meta">Running in another terminal. Open it here once it's closed there.</span>
      )}
      {row.status === "unread" && <button className="btn" onClick={() => run(() => api.markRead(row.id))}>Mark read</button>}
      <button className="btn" onClick={() => run(() => api.setPinned(row.id, !row.pinned))}>{row.pinned ? "Unpin" : "Pin"}</button>
      <button className="btn" onClick={() => run(() => api.setArchived([row.id], !row.archived))}>{row.archived ? "Unarchive" : "Archive"}</button>
      <button className="btn" onClick={() => run(() => api.setHidden([row.id], !row.hidden))}>{row.hidden ? "Unhide" : "Hide"}</button>
      <button className="btn" onClick={onRename}>Rename</button>
      {row.status !== "gone" && <button className="btn" onClick={copy}>Copy command</button>}
      {copied && <span className="meta">{copied}</span>}
      {row.status !== "running" && <button className="btn" onClick={() => setConfirm(true)}>Delete…</button>}
      {confirm && <DeleteDialog ids={[row.id]} title={row.title} onClose={() => setConfirm(false)} onDone={onChanged} />}
    </div>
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

export function TranscriptPane({ id, version, filter }: { id: string; version: string | null; filter?: string }) {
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
  if (filter !== undefined) {
    // Find in the whole session: only turns with a match, matches marked.
    const hits = turnsMatching(turns, filter);
    return (
      <>
        <span className="cap">{filter.trim() ? `${hits.length} of ${turns.length} turns match` : `All ${turns.length} turns`}</span>
        {hits.map((n) => <TurnView key={n} turn={turns[n]} mark={filter.trim()} />)}
      </>
    );
  }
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

function SessionUsageLine({ id }: { id: string }) {
  const u = useLive(() => api.sessionUsage(id), [id]);
  if (!u) return null;
  const parts: string[] = [];
  if (u.share !== null) parts.push(`used ~${u.share}% of a 5-hour window`);
  if (u.range) parts.push(`sessions here usually use ${u.range[0]}–${u.range[1]}%`);
  return (
    <>
      {parts.length > 0 && <div className="meta">{parts.join(" · ")}</div>}
      {u.skills_used.length > 0 && (
        <div className="chips"><span className="meta">Skills used:</span>{u.skills_used.map((s) => <span key={s} className="chip mono skillchip">{s}</span>)}</div>
      )}
    </>
  );
}
