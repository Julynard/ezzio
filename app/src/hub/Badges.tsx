import { orgBadge } from "./model";

export function Badges({ orgIds }: { orgIds: string[] }) {
  return (
    <span className="badges">
      {orgIds.map((o) => {
        const b = orgBadge(o);
        return (
          <span key={o} className="badge" title={`Account ${b.label}`} style={{ color: b.fg, background: b.bg, borderColor: b.border }}>
            {b.label}
          </span>
        );
      })}
    </span>
  );
}
