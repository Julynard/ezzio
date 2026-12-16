import { useEffect, useState } from "react";
import { api, onClipboardChanged, type ClipItem, type TabStatus } from "../api";
import { AccountChip } from "../hub/Badges";
import { useAccounts } from "../accounts/context";
import { asOfText, minutesText } from "../usage/format";
import { Bar } from "../usage/Bar";
import { useLive } from "../usage/useLive";

export function UsagePanel({ status, visible, onClose }: { status: TabStatus | null; visible: boolean; onClose: () => void }) {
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
          <Bar label="5-hour window" pct={a.five_hour?.pct ?? null} />
          <Bar label="Weekly" pct={a.seven_day?.pct ?? null} />
        </div>
      ))}
      {near.map((a) => (
        <p key={a.org} className="notice">{byOrg(a.org)?.name ?? a.org.slice(0, 4)} is near its 5-hour limit ({a.five_hour!.pct}%).</p>
      ))}
      {status && (
        <div className="card">
          <div className="cap">This session</div>
          <Bar label="Context used" pct={status.context_pct} />
          {status.share !== null && <div className="row-line"><span>This session so far</span><span className="mono">~{status.share}% of 5h</span></div>}
          {status.minutes_left !== null && (
            <span className="meta">At this pace, the 5-hour limit is reached in about {minutesText(status.minutes_left)}.</span>
          )}
          {status.resets_first && <span className="meta">At this pace, the 5-hour window resets before you reach the limit.</span>}
        </div>
      )}
      <span className="meta">Numbers come from each account's latest status line, so an account shows its last known value until one of its sessions runs again.</span>
      <ClipboardList visible={visible} />
    </aside>
  );
}

// Recent copies, newest first. Kept in memory only, gone when Ezzio quits;
// copies a password manager marks as private are never listed.
function ClipboardList({ visible }: { visible: boolean }) {
  const [items, setItems] = useState<ClipItem[] | null>(null);
  const [copied, setCopied] = useState<number | null>(null);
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
        <div key={c.id} className="clip-item">
          <span className="mono clip-text" title={c.preview.length < c.chars ? `${c.preview}…` : c.preview}>{c.preview}</span>
          <button className="btn slim" onClick={() => copy(c.id)}>{copied === c.id ? "Copied" : "Copy"}</button>
        </div>
      ))}
    </section>
  );
}
