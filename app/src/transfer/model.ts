// Export setup / Import setup (see crates/ezzio-core/src/transfer.rs).
export type Kind =
  | "instructions" | "settings" | "keys" | "script" | "skill" | "command" | "agent" | "rule" | "style"
  | "hooks" | "templates" | "memory" | "plugins" | "accounts" | "groups";

export type Item = { id: string; kind: Kind; label: string; dir: string; org: string | null; files: number; bytes: number };
export type LeftOut = { item: string; path: string; why: string };
export type Inventory = { items: Item[]; left_out: LeftOut[] };
export type Exported = { path: string; files: number; left_out: LeftOut[] };

export type PlanFile = { path: string; state: "new" | "replace" | "same"; before: string | null; after: string | null };
export type PlanItem = { id: string; kind: Kind; label: string; dir: string; files: PlanFile[]; problem: string | null; fingerprint: string };
export type ImportPlan = { made_at: string; home_from: string; home_to: string; items: PlanItem[] };
export type ImportDone = {
  written: number; backup: string | null; failed: [string, string][]; dirs: string[]; plugin_commands: string[];
  added: number; sign_in: [string, string][]; can_install_plugins: boolean; note: string | null;
};

const SECTIONS: [string, Kind[]][] = [
  ["Instructions and settings", ["instructions", "settings", "keys", "script", "rule", "style", "hooks", "templates"]],
  ["Skills, commands and agents", ["skill", "command", "agent"]],
  ["Plugins", ["plugins"]],
  ["Memories, by project", ["memory"]],
  ["Ezzio", ["accounts", "groups"]],
];

// Items under a heading each, empty headings left out.
export function sections<T extends { kind: Kind }>(items: T[]): { title: string; items: T[] }[] {
  return SECTIONS.map(([title, kinds]) => ({ title, items: items.filter((i) => kinds.includes(i.kind)) })).filter((s) => s.items.length > 0);
}

// The accounts found in the items. With more than one, nothing is ticked until
// the person picks an account, so one account's things never leave by default.
export function orgsOf(items: Item[]): string[] {
  return [...new Set(items.flatMap((i) => (i.org ? [i.org] : [])))];
}

export function startingPicks(items: Item[]): Set<string> {
  return new Set(orgsOf(items).length > 1 ? [] : items.map((i) => i.id));
}

// Ticking an account ticks its items; unticking it unticks them.
export function pickOrg(picked: Set<string>, items: Item[], org: string, on: boolean): Set<string> {
  const next = new Set(picked);
  for (const i of items.filter((i) => i.org === org)) if (on) next.add(i.id); else next.delete(i.id);
  return next;
}

// Accounts with something ticked: only their names and folder rules go along.
export function orgsPicked(picked: Set<string>, items: Item[]): string[] {
  return orgsOf(items.filter((i) => picked.has(i.id)));
}

export function toggle<T>(picked: Set<T>, id: T): Set<T> {
  const next = new Set(picked);
  if (!next.delete(id)) next.add(id);
  return next;
}

// "3 new, 1 replaced", or "Already the same".
export function changeText(i: PlanItem): string {
  if (i.problem) return i.problem;
  const n = (s: PlanFile["state"]) => i.files.filter((f) => f.state === s).length;
  const parts = [n("new") && `${n("new")} new`, n("replace") && `${n("replace")} ${i.kind === "settings" ? "changed" : "replaced"}`].filter(Boolean);
  return parts.length ? parts.join(", ") : "Already the same";
}

export const importable = (i: PlanItem) => !i.problem && i.files.some((f) => f.state !== "same");

export const exportName = (now: Date) => {
  const two = (n: number) => String(n).padStart(2, "0");
  return `ezzio-setup-${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}.zip`;
};
