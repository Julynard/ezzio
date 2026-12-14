import { badgeColors } from "../accounts/model";
import { useAccounts } from "../accounts/context";
import { orgBadge } from "./model";

// One badge per account: its letter in its colour (named in the tooltip).
export function Badges({ orgIds }: { orgIds: string[] }) {
  const { byOrg } = useAccounts();
  return (
    <span className="badges">
      {orgIds.map((o) => {
        const a = byOrg(o);
        const c = a ? badgeColors(a.color) : orgBadge(o);
        return (
          <span key={o} className="badge" title={a ? a.name : `Account ${o.slice(0, 4)}`} style={{ color: c.fg, background: c.bg, borderColor: c.border }}>
            {a ? a.letter : o.slice(0, 4)}
          </span>
        );
      })}
    </span>
  );
}

// The account's name as a chip (detail pane, usage).
export function AccountChip({ org }: { org: string }) {
  const { byOrg } = useAccounts();
  const a = byOrg(org);
  const c = a ? badgeColors(a.color) : orgBadge(org);
  return <span className="chip" style={{ color: c.fg, background: c.bg, borderColor: c.border }}>{a ? a.name : `Account ${org.slice(0, 4)}`}</span>;
}

export function accountName(byOrg: (o: string) => { name: string } | undefined, org: string): string {
  return byOrg(org)?.name ?? org.slice(0, 4);
}
