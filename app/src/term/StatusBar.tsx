import type { TabStatus } from "../api";
import { minutesText } from "../usage/format";

// The mockup's status strip, from the session's status line. Missing items are left out.
export function StatusBar({ s }: { s: TabStatus | null }) {
  if (!s) return null;
  const parts: string[] = [];
  if (s.folder) parts.push(s.folder);
  if (s.branch) parts.push(s.branch);
  if (s.model) parts.push(s.model);
  if (s.context_pct !== null) parts.push(`ctx ${s.context_pct}%`);
  if (s.five_hour || s.seven_day) {
    let limits = `5h ${s.five_hour ? `${s.five_hour.pct}%` : "?"} · 7d ${s.seven_day ? `${s.seven_day.pct}%` : "?"}`;
    if (s.minutes_left !== null) limits += ` · ~${minutesText(s.minutes_left)} left at this pace`;
    else if (s.resets_first) limits += " · resets before the limit at this pace";
    parts.push(limits);
  }
  if (s.skill) parts.push(`skill: ${s.skill[0]}`);
  if (s.background) parts.push(`${s.background} in background`);
  if (!parts.length) return <div className="statusbar mono"><span className="meta">No status line yet. Connect Ezzio in Settings to see model, context and limits.</span></div>;
  return (
    <div className="statusbar mono">
      {parts.map((p, i) => <span key={i} className={i === 0 ? "" : "sep"}>{p}</span>)}
      <span className="meta src">read from the session's status line</span>
    </div>
  );
}
