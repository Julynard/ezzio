import { api } from "../api";
import { badgeColors } from "./model";
import { useAccounts } from "./context";

// "New sessions use": the default account for tabs Ezzio opens.
export function AccountSwitch({ onAdd }: { onAdd?: () => void }) {
  const { accounts, refresh } = useAccounts();
  const withLogin = accounts.filter((a) => a.login_dir);
  return (
    <div className="acct-switch">
      {withLogin.map((a) => {
        const c = badgeColors(a.color);
        return (
          <button key={a.org} className={a.is_default ? "acct on" : "acct"} aria-pressed={a.is_default}
            style={a.is_default ? { borderColor: c.border, background: c.bg } : undefined}
            onClick={() => api.setDefaultAccount(a.org).then(refresh)}>
            <span className="badge" style={{ color: c.fg, background: c.bg, borderColor: c.border }}>{a.letter}</span>{a.name}
          </button>
        );
      })}
      {onAdd && <button className="acct add" onClick={onAdd}>+ Add account</button>}
    </div>
  );
}
