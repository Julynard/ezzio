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
import { badgeColors } from "../accounts/model";
import { SessionFiles } from "../files/SessionFiles";
import { Menu, type MenuItem } from "../ui/Menu";
import { act, notify } from "../ui/notify";
import { dateTime, groupSkills, statusLabel, type HubRow } from "./model";

type DetailProps = { none?: boolean; row: HubRow | null; prompts: number | null; background: BackgroundTask[]; groups: Group[]; onChanged: () => void };

// Top: what the session is. Middle: its transcript. Bottom, always in view:
// opening it again. Everything else is in the "⋯" menu.
export function Detail({ none, row, prompts, background, groups, onChanged }: DetailProps) {
  if (!row && none) return (
    <section className="detail welcome-side">
      <h2>Welcome to Ezzio</h2>
      <p className="meta">Each Claude Code session gets a tab. Dots mean Claude is working, orange means it's done and waiting for you.</p>
      <p className="meta">Past sessions stay here, searchable with Ctrl+K, even after Claude Code cleans them up.</p>
    </section>
  );
  if (!row) return <section className="detail"><p className="meta">Pick a session to see it here.</p></section>;
  return (
    <section className="detail split" aria-label="Session detail">
      <div className="detail-body" key={row.id}>
        <Head row={row} prompts={prompts} groups={groups} onChanged={onChanged} />
        {background.length > 0 && (
          <div className="card">
            <div className="cap">Background · {background.length} still running</div>
            {background.map((b) => (
              <div key={b.tool_use_id} className="row-line">
                <span className="clip"><i className="spin" aria-hidden="true" /> {b.description || (b.kind === "agent" ? "Sub-agent" : "Command")}</span>
                <span className="meta nowrap">{b.started_at ? relativeTime(b.started_at) : ""}</span>
              </div>
            ))}
          </div>
        )}
        {row.status === "gone" ? <GoneCard id={row.id} /> : <TranscriptPane id={row.id} version={row.lastActivity} />}
        <SessionFiles id={row.id} />
      </div>
      <Continue row={row} />
    </section>
  );
}

function Head({ row, prompts, groups, onChanged }: { row: HubRow; prompts: number | null; groups: Group[]; onChanged: () => void }) {
  const [renaming, setRenaming] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const run = async (f: () => Promise<unknown>, done: string) => { if (await act(f, done)) onChanged(); };
  const copy = () => act(async () => navigator.clipboard.writeText(await api.resumeCommand(row.id)), "Resume command copied");
  const items: MenuItem[] = [
    { label: "Rename", run: () => setRenaming(true) },
    { label: row.pinned ? "Unpin" : "Pin", run: () => run(() => api.setPinned([row.id], !row.pinned), row.pinned ? "Session unpinned" : "Session pinned") },
  ];
  if (row.status === "unread") items.push({ label: "Mark read", run: () => run(() => api.markRead(row.id), "Marked read") });
  if (row.status !== "gone") items.push({ label: "Copy resume command", run: copy });
  // Text picked in the transcript: kept out of search and Ezzio's copies from now on.
  items.push({ label: "Protect selected text", run: () => {
    const text = window.getSelection()?.toString().trim() ?? "";
    if (!text) notify("Select the key or password in the transcript first.", "error");
    else act(() => api.protectText(text), "Protected: Ezzio is taking it out of its copies");
  } });
  items.push(
    "line",
    { label: row.archived ? "Unarchive" : "Archive", run: () => run(() => api.setArchived([row.id], !row.archived), row.archived ? "Session unarchived" : "Session archived") },
    { label: row.hidden ? "Unhide" : "Hide", run: () => run(() => api.setHidden([row.id], !row.hidden), row.hidden ? "Session is visible again" : "Session hidden") },
  );
  if (row.status !== "running") items.push("line", { label: "Delete…", danger: true, run: () => setConfirm(true) });

  return (
    <>
      <div className="row-line">
        <div className="chips">
          {row.orgIds.map((o) => <AccountChip key={o} org={o} />)}
          <span className={`tag status ${row.status}`}>{statusLabel(row.status)}</span>
          {row.pinned && <span className="tag">Pinned</span>}
          {row.archived && <span className="tag">Archived</span>}
          {row.hidden && <span className="tag">Hidden</span>}
        </div>
        <Menu label="More actions" items={items} />
      </div>
      <Title row={row} editing={renaming} setEditing={setRenaming} onChanged={onChanged} />
      <Facts row={row} prompts={prompts} />
      <div className="chips">
        {row.groupIds.map((gid) => {
          const g = groups.find((x) => x.id === gid);
          if (!g) return null;
          return (
            <span key={gid} className="tag">
              <i className="swatch" style={{ background: g.color }} />{g.name}
              <button className="x" aria-label={`Remove from ${g.name}`} onClick={() => run(() => api.removeFromGroup(gid, [row.id]), `Removed from ${g.name}`)}>×</button>
            </span>
          );
        })}
        <GroupPicker small groups={groups} n={1} noun="session" add={(g) => api.addToGroup(g, [row.id])} onDone={onChanged} />
      </div>
      {confirm && <DeleteDialog ids={[row.id]} title={row.title} onClose={() => setConfirm(false)} onDone={onChanged} />}
    </>
  );
}

// One line of facts, then the skills used, grouped by plugin.
function Facts({ row, prompts }: { row: HubRow; prompts: number | null }) {
  const term = useTerm();
  const u = useLive(() => api.sessionUsage(row.id), [row.id]);
  const facts = [row.project, dateTime(row.lastActivity)];
  if (prompts !== null) facts.push(`${prompts} ${prompts === 1 ? "turn" : "turns"}`);
  if (u && u.share !== null) facts.push(`~${u.share}% of a 5-hour window`);
  const hint = [
    `Last updated ${dateTime(row.lastActivity) || "unknown"}`,
    `Created ${dateTime(row.startedAt) || "unknown"}`,
    u?.range ? `Sessions here usually use ${u.range[0]}–${u.range[1]}% of a 5-hour window` : "",
  ].filter(Boolean).join("\n");
  const skills = groupSkills(u?.skills_used ?? []);
  return (
    <>
      <div className="meta facts" title={hint}>{facts.filter(Boolean).join(" · ")}</div>
      {skills.length > 0 && (
        <div className="skills">
          <span className="cap">Skills used</span>
          {skills.map((g) => (
            <div key={g.plugin ?? ""} className="skillgroup">
              {skills.length > 1 || g.plugin ? <span className="meta">{g.plugin ?? "Other"}</span> : null}
              <span className="chips">{g.skills.map((s) => (
                <button key={s} className="tag mono" title="Show in Skills" onClick={() => term.showSkill(g.plugin ? `${g.plugin}:${s}` : s, row.orgIds[0] ?? null)}>{s}</button>
              ))}</span>
            </div>
          ))}
        </div>
      )}
    </>
  );
}

// Opening the session again, as its own account or another one.
function Continue({ row }: { row: HubRow }) {
  const term = useTerm();
  const { accounts } = useAccounts();
  const isOpen = term.openSessions.includes(row.id);
  if (!canOpenInTerminal(row.status, isOpen, !!row.fromArchive)) {
    if (row.status !== "running") return null;
    return <div className="detail-foot"><span className="meta">Running in another terminal. Open it here once it's closed there.</span></div>;
  }
  const others = isOpen ? [] : accounts.filter((a) => a.login_dir && !row.orgIds.includes(a.org));
  return (
    <div className="detail-foot">
      <button className="btn primary big" onClick={() => term.open({ kind: "Resume", session_id: row.id })}>
        {isOpen ? "Go to its terminal tab" : "Open in Ezzio terminal"}
      </button>
      {others.map((a) => {
        const c = badgeColors(a.color);
        return (
          <button key={a.org} className="btn big" style={{ color: c.fg, background: c.bg, borderColor: c.border }} onClick={() => term.resumeAs(row.id, a.org)}>
            Resume as {a.name}
          </button>
        );
      })}
    </div>
  );
}

type TitleProps = { row: HubRow; editing: boolean; setEditing: (on: boolean) => void; onChanged: () => void };

function Title({ row, editing, setEditing, onChanged }: TitleProps) {
  const [name, setName] = useState(row.title);
  useEffect(() => setName(row.title), [row.id, row.title, editing]);
  const save = async (value: string | null) => {
    if (!(await act(() => api.renameSession(row.id, value), "Session renamed"))) return;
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
