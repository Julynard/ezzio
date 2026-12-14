import { barTone } from "./format";

export function Bar({ label, pct }: { label: string; pct: number | null }) {
  return (
    <div className="ubar">
      <div className="row-line"><span>{label}</span><span className="mono">{pct === null ? "unknown" : `${pct}%`}</span></div>
      <div className="track"><div className={`fill ${pct === null ? "" : barTone(pct)}`} style={{ width: `${pct ?? 0}%` }} /></div>
    </div>
  );
}
