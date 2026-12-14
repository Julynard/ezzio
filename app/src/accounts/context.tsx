import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { api, onAccountsChanged, onDirsReady } from "../api";
import type { Account } from "./model";

type Ctx = { accounts: Account[]; byOrg: (org: string) => Account | undefined; refresh: () => void };

const AccountsContext = createContext<Ctx>({ accounts: [], byOrg: () => undefined, refresh: () => {} });

export function AccountsProvider({ children }: { children: ReactNode }) {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const refresh = () => { api.listAccounts().then(setAccounts, () => {}); };
  useEffect(() => {
    refresh();
    // Changes from either window (default, names), new folders, and every
    // minute for new sign-ins. Not on every scan: it reads each .claude.json.
    const subs = [onDirsReady(refresh), onAccountsChanged(refresh)];
    const tick = setInterval(refresh, 60_000);
    return () => { clearInterval(tick); subs.forEach((p) => p.then((off) => off())); };
  }, []);
  const byOrg = (org: string) => accounts.find((a) => a.org === org);
  return <AccountsContext.Provider value={{ accounts, byOrg, refresh }}>{children}</AccountsContext.Provider>;
}

export const useAccounts = () => useContext(AccountsContext);
