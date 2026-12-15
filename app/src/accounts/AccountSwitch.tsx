import { api } from "../api";
import { badgeColors } from "./model";
import { useAccounts } from "./context";
import { act } from "../ui/notify";

// "New sessions use": the default account for tabs Ezzio opens.
export function AccountSwitch() {
  const { accounts, refresh } = useAccounts();
  const withLogin = accounts.filter((a) => a.login_dir);
  return (
    <div className="acct-switch">
      {withLogin.map((a) => {
        const c = badgeColors(a.color);
        return (
          <button key={a.org} className={a.is_default ? "acct on" : "acct"} aria-pressed={a.is_default}
            style={a.is_default ? { borderColor: c.border, background: c.bg, color: c.fg } : undefined}
            onClick={() => { if (!a.is_default) act(() => api.setDefaultAccount(a.org), `New sessions use ${a.name}`).then(refresh); }}>
            <span aria-hidden="true">{a.letter}</span>{a.name}
          </button>
        );
      })}
    </div>
  );
}
