// Accounts as the window shows them (see crates/ezzio-core/src/accounts.rs).
export type Account = {
  org: string;
  name: string;
  color: string;
  letter: string;
  login_dir: string | null;
  extra_dirs: string[];
  is_default: boolean;
};

export const ACCOUNT_COLORS = ["#E8964A", "#5B8DEF", "#4CC38A", "#C084FC", "#F472B6", "#FACC15"];

// A badge in the account's colour: coloured text and border on a faint tint.
export function badgeColors(color: string): { fg: string; bg: string; border: string } {
  return { fg: color, border: color, bg: `${color}26` };
}

// The folder a new session starts in: the chosen account's, else the default's.
export function newSessionDir(accounts: Account[], chosenOrg: string | null): string | null {
  const a = chosenOrg ? accounts.find((x) => x.org === chosenOrg) : accounts.find((x) => x.is_default);
  return a?.login_dir ?? null;
}
