// Pure logic behind the Skills tab.
export type SkillSource = { kind: "own" } | { kind: "synced" } | { kind: "plugin"; plugin: string; key: string };

export type Skill = {
  name: string;
  aliases: string[];
  description: string;
  source: SkillSource;
  file: string;
  state: "on" | "name-only" | "user-invocable-only" | "off";
  size: "none" | "small" | "medium" | "large";
  uses: number;
  last_used: string | null;
};
export type Plugin = { name: string; key: string; on: boolean; skills: number };
export type SkillList = { skills: Skill[]; plugins: Plugin[] };
// What a switch changes (see skills.rs): one skill, or a whole plugin.
export type Switch = { kind: "skill" | "plugin"; key: string };

export type SkillTab = "recent" | "all" | "own" | "plugin" | "off" | "unused";
export const TABS: { id: SkillTab; label: string; note: string }[] = [
  { id: "recent", label: "Used recently", note: "Skills used in the last 30 days, most used first." },
  { id: "all", label: "All", note: "Every installed skill for this account, A to Z." },
  { id: "own", label: "Yours", note: "Skills in your own skills folder." },
  { id: "plugin", label: "Plugins", note: "Skills that came with plugins. They turn on and off with their plugin." },
  { id: "off", label: "Turned off", note: "Installed but turned off for this account." },
  { id: "unused", label: "Unused", note: "Installed and on, but not used in 30 days: candidates to turn off." },
];

const RECENT_MS = 30 * 86_400_000;
export const usedRecently = (s: Skill, now = Date.now()) => s.last_used !== null && now - new Date(s.last_used).getTime() < RECENT_MS;

export function inTab(s: Skill, tab: SkillTab, now = Date.now()): boolean {
  switch (tab) {
    case "recent": return usedRecently(s, now);
    case "all": return true;
    case "own": return s.source.kind === "own";
    case "plugin": return s.source.kind === "plugin";
    case "off": return s.state === "off";
    case "unused": return s.state !== "off" && !usedRecently(s, now);
  }
}

// The rows of a tab, narrowed to a plugin and to the typed words.
export function rowsFor(all: Skill[], tab: SkillTab, plugin: string | null, typed: string, now = Date.now()): Skill[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  const rows = all.filter((s) => {
    if (!inTab(s, tab, now)) return false;
    if (plugin !== null && !(s.source.kind === "plugin" && s.source.key === plugin)) return false;
    const text = `${s.name} ${s.description}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
  return tab === "recent" ? rows.sort((a, b) => b.uses - a.uses || a.name.localeCompare(b.name)) : rows;
}

export function sourceLabel(s: Skill): string {
  if (s.source.kind === "own") return "Your skills";
  return s.source.kind === "synced" ? "claude.ai" : `${s.source.plugin} plugin`;
}

export function stateLabel(s: Skill, account: string): string {
  switch (s.state) {
    case "off": return `Off for ${account}`;
    case "name-only": return `On for ${account}, listed by name only`;
    case "user-invocable-only": return `Only when you type it`;
    default: return `On for ${account}`;
  }
}

export const SIZE_LABEL: Record<Skill["size"], string> = {
  none: "None: it loads only when you type it", small: "Small", medium: "Medium", large: "Large",
};

// Only the lines that differ, with a line of context around them.
export function changedLines(before: string, after: string): { sign: " " | "-" | "+"; text: string }[] {
  const a = before.split("\n");
  const b = after.split("\n");
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let end = 0;
  while (end < a.length - start && end < b.length - start && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
  const line = (sign: " " | "-" | "+") => (text: string) => ({ sign, text });
  return [
    ...a.slice(Math.max(0, start - 1), start).map(line(" ")),
    ...a.slice(start, a.length - end).map(line("-")),
    ...b.slice(start, b.length - end).map(line("+")),
    ...a.slice(a.length - end, a.length - end + 1).map(line(" ")),
  ];
}

// "\\wsl.localhost\Ubuntu\home\you\.claude\skills\x" → "~/.claude/skills/x"
export function shortPath(file: string): string {
  return file
    .replace(/^\\\\wsl(?:\.localhost|\$)\\[^\\]+\\home\\[^\\]+/i, "~")
    .replace(/^[A-Z]:\\Users\\[^\\]+/i, "~")
    .replace(/\\/g, "/");
}
