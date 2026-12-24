import { useEffect, useState } from "react";
import { api, onClipboardChanged, type ClipItem, type TabStatus } from "../api";
import { AccountChip } from "../hub/Badges";
import { useAccounts } from "../accounts/context";
import { asOfText, minutesText, resetText } from "../usage/format";
import { Bar } from "../usage/Bar";
import { useLive } from "../usage/useLive";

export function UsagePanel({ status, visible, onClose, onCompact }: { status: TabStatus | null; visible: boolean; onClose: () => void; onCompact?: () => void }) {
  const accounts = useLive(() => api.accountUsage(), [], visible) ?? [];
  const { byOrg } = useAccounts();
  const near = accounts.filter((a) => (a.five_hour?.pct ?? 0) >= 80);
  return (
    <aside className="usage" aria-label="Usage and clipboard">
      <div className="row-line"><button className="usage-fold" aria-label="Hide usage and clipboard" title="Hide usage and clipboard" onClick={onClose}>›</button><h2>Plan usage</h2></div>
      {accounts.length === 0 && <p className="meta">No usage yet. It appears once a connected session updates its status line.</p>}
      {accounts.map((a) => (
        <div key={a.org} className="card">
          <div className="row-line"><AccountChip org={a.org} /><span className="meta">as of {asOfText(a.as_of)}</span></div>
          <Bar label="5-hour window" pct={a.five_hour?.pct ?? null} note={resetText(a.five_hour?.resets_at)} />
          <Bar label="Weekly" pct={a.seven_day?.pct ?? null} note={resetText(a.seven_day?.resets_at)} />
        </div>
      ))}
      {near.map((a) => (
        <p key={a.org} className="notice">{byOrg(a.org)?.name ?? a.org.slice(0, 4)} is near its 5-hour limit ({a.five_hour!.pct}%).</p>
      ))}
      {status && (
        <div className="card">
          <div className="row-line">
            <span className="cap">This session</span>
            <button className="btn small" disabled={!onCompact} title="Types /compact in the terminal. Press Enter to run it: Claude sums up the conversation so far to free up context." onClick={onCompact}>Compact</button>
          </div>
          <Bar label="Context used" pct={status.context_pct} />
          {status.share !== null && <div className="row-line"><span>This session so far</span><span className="mono">~{status.share}% of 5h</span></div>}
          {status.minutes_left !== null && (
            <span className="meta">At this pace, the 5-hour limit is reached in about {minutesText(status.minutes_left)}.</span>
          )}
          {status.resets_first && <span className="meta">At this pace, the 5-hour window resets before you reach the limit.</span>}
        </div>
      )}
      <span className="meta">Numbers come from each account's latest status line, so an account shows its last known value until one of its sessions runs again, or no number once that limit has reset.</span>
      <ClipboardList visible={visible} />
    </aside>
  );
}

// Recent copies, newest first. Kept in memory only, gone when Ezzio quits;
// copies a password manager marks as private are never listed.
function ClipboardList({ visible }: { visible: boolean }) {
  const [items, setItems] = useState<ClipItem[] | null>(null);
  const [copied, setCopied] = useState<number | null>(null);
  const [open, setOpen] = useState<ClipItem | null>(null);
  useEffect(() => {
    if (!visible) return;
    let live = true;
    const load = () => api.clipboardRecent().then((l) => live && setItems(l), () => {});
    load();
    const sub = onClipboardChanged(load);
    return () => { live = false; sub.then((off) => off()); };
  }, [visible]);
  useEffect(() => {
    if (copied === null) return;
    const t = setTimeout(() => setCopied(null), 1200);
    return () => clearTimeout(t);
  }, [copied]);
  const copy = (id: number) => api.clipboardCopy(id).then(() => setCopied(id), () => {});
  return (
    <section className="clips" aria-label="Clipboard">
      <h2>Clipboard</h2>
      {items?.length === 0 && <p className="meta">Text you copy shows here, newest first.</p>}
      {items?.map((c) => (
        <div
          key={c.id}
          className="clip-item"
          role="button"
          tabIndex={0}
          title="Show all of it"
          onClick={() => setOpen(c)}
          onKeyDown={(ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); setOpen(c); } }}
        >
          <span className="mono clip-text">{c.preview}</span>
          <CopyIcon done={copied === c.id} onCopy={() => copy(c.id)} />
        </div>
      ))}
      {open && <ClipView item={open} copied={copied === open.id} onCopy={() => copy(open.id)} onClose={() => setOpen(null)} />}
    </section>
  );
}

function CopyIcon({ done, onCopy }: { done: boolean; onCopy: () => void }) {
  return (
    <button
      className="clip-copy"
      aria-label={done ? "Copied" : "Copy"}
      title={done ? "Copied" : "Copy"}
      onClick={(ev) => { ev.stopPropagation(); onCopy(); }}
      onKeyDown={(ev) => ev.stopPropagation()}
    >
      {done
        ? <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
        : <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V6a2 2 0 0 1 2-2h9" /></svg>}
    </button>
  );
}

// The whole copy, in a modal.
function ClipView({ item, copied, onCopy, onClose }: { item: ClipItem; copied: boolean; onCopy: () => void; onClose: () => void }) {
  const [text, setText] = useState<string | null>(null);
  const [gone, setGone] = useState(false);
  useEffect(() => { api.clipboardText(item.id).then(setText, () => setGone(true)); }, [item.id]);
  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => { if (ev.key === "Escape") onClose(); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="modal-back" onClick={onClose}>
      <div className="card modal clip-modal" role="dialog" aria-label="Copied text" onClick={(ev) => ev.stopPropagation()}>
        <div className="row-line">
          <h2>Copied text</h2>
          <span className="meta">{item.chars.toLocaleString()} {item.chars === 1 ? "character" : "characters"}</span>
        </div>
        {gone
          ? <p className="meta">That copy is no longer in the list.</p>
          : <pre className="mono clip-full">{text ?? item.preview}</pre>}
        <div className="actions">
          <button className="btn primary" disabled={gone} onClick={onCopy}>{copied ? "Copied" : "Copy"}</button>
          <button className="btn" autoFocus onClick={onClose}>Close</button>
        </div>
      </div>
    </div>
  );
}
