import { barTone } from "./format";

export function Bar({ label, pct, note }: { label: string; pct: number | null; note?: string | null }) {
  return (
    <div className="ubar">
      <div className="row-line"><span>{label}</span><span className="mono">{pct === null ? "no recent data" : `${pct}%`}</span></div>
      <div className="track"><div className={`fill ${pct === null ? "" : barTone(pct)}`} style={{ width: `${pct ?? 0}%` }} /></div>
      {note && <span className="meta">{note}</span>}
    </div>
  );
}
