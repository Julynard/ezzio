import { api } from "../api";
import { useAccounts } from "../accounts/context";
import { useTerm } from "../term/context";
import { Dropdown } from "../ui/Dropdown";
import { act } from "../ui/notify";

// Top of the Sessions screen: start Claude Code, and the account new
// sessions use unless a folder rule or the dialog picks another.
export function NewSessionBar() {
  const term = useTerm();
  const { accounts, refresh } = useAccounts();
  const signedIn = accounts.filter((a) => a.login_dir);
  const current = signedIn.find((a) => a.is_default);
  const use = (org: string) => {
    const name = signedIn.find((a) => a.org === org)?.name;
    act(() => api.setDefaultAccount(org), `New sessions use ${name}`).then(refresh);
  };
  return (
    <div className="newbar">
      <button className="btn primary" onClick={term.newSession} title="Start Claude Code in a folder">+ New session</button>
      {signedIn.length > 1 && (
        <Dropdown field prefix="using" label="Account for new sessions" value={current?.org ?? ""} onChange={use}
          options={signedIn.map((a) => ({ value: a.org, label: a.name, color: a.color }))} />
      )}
    </div>
  );
}
