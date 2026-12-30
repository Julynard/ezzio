// Accounts as the window shows them (see crates/ezzio-core/src/accounts.rs).
import { ink } from "../theme/store";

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
// Light themes darken the text.
export function badgeColors(color: string): { fg: string; bg: string; border: string } {
  return { fg: ink(color), border: color, bg: `${color}26` };
}

// The folder a new session starts in: the chosen account's, else the default's.
export function newSessionDir(accounts: Account[], chosenOrg: string | null): string | null {
  const a = chosenOrg ? accounts.find((x) => x.org === chosenOrg) : accounts.find((x) => x.is_default);
  return a?.login_dir ?? null;
}

// Where a folder lives: a WSL distro, or Windows itself.
const placeOf = (dir: string) => /^\\\\(?:wsl\.localhost|wsl\$)\\([^\\]+)/i.exec(dir)?.[1].toLowerCase() ?? "native";

// The folder a session in a known project starts in: the folder rule's
// account, else the default account. Not simply where the project's sessions
// are kept: accounts can share that folder, so it doesn't say whose they are.
// It is used only when there is no default account in the project's own place.
export function projectSessionDir(accounts: Account[], ruleOrg: string | null, projectDir: string): string {
  const rule = ruleOrg ? accounts.find((a) => a.org === ruleOrg)?.login_dir : null;
  if (rule) return rule;
  const standard = newSessionDir(accounts, null);
  return standard && placeOf(standard) === placeOf(projectDir) ? standard : projectDir;
}
