import { api, type TabStatus } from "../api";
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
    <aside className="usage" aria-label="Plan usage">
      <div className="row-line"><button className="usage-fold" aria-label="Hide plan usage" title="Hide plan usage" onClick={onClose}>›</button><h2>Plan usage</h2></div>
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
    </aside>
  );
}
