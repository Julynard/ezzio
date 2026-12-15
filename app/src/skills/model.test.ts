import { describe, expect, it } from "vitest";
import { changedLines, rowsFor, shortPath, type Skill, type SkillTab } from "./model";

const now = Date.UTC(2026, 11, 15);
const ago = (days: number) => new Date(now - days * 86_400_000).toISOString();
const skill = (name: string, over: Partial<Skill> = {}): Skill => ({
  name, aliases: [name], description: "", source: { kind: "own" }, file: "", state: "on", size: "small", uses: 0, last_used: null, ...over,
});
const superp = { kind: "plugin", plugin: "superpowers", key: "superpowers@x" } as const;
const all = [
  skill("clipboard", { uses: 48, last_used: ago(1) }),
  skill("old", { uses: 3, last_used: ago(40) }),
  skill("stopped", { state: "off" }),
  skill("superpowers:plan", { uses: 60, last_used: ago(2), source: superp, description: "Write a build plan" }),
  skill("superpowers:spare", { source: superp }),
  skill("xlsx", { source: { kind: "synced" } }),
];
const names = (tab: SkillTab, plugin: string | null = null, typed = "") => rowsFor(all, tab, plugin, typed, now).map((s) => s.name);

describe("rowsFor", () => {
  it("puts each skill in the right tabs", () => {
    expect(names("recent")).toEqual(["superpowers:plan", "clipboard"]);
    expect(names("all")).toHaveLength(6);
    expect(names("own")).toEqual(["clipboard", "old", "stopped"]);
    expect(names("plugin")).toEqual(["superpowers:plan", "superpowers:spare"]);
    expect(names("off")).toEqual(["stopped"]);
    expect(names("unused")).toEqual(["old", "superpowers:spare", "xlsx"]);
  });
  it("narrows by plugin and by words in the name or description", () => {
    expect(names("all", "superpowers@x")).toEqual(["superpowers:plan", "superpowers:spare"]);
    expect(names("all", null, "BUILD super")).toEqual(["superpowers:plan"]);
  });
});

describe("changedLines", () => {
  it("shows what changes with a line around it", () => {
    expect(changedLines('{\n  "a": 1,\n  "b": 2\n}\n', '{\n  "a": 1,\n  "x": "off",\n  "b": 2\n}\n').map((l) => l.sign + l.text)).toEqual(['   "a": 1,', '+  "x": "off",', '   "b": 2']);
  });
  it("handles a file that doesn't exist yet", () => {
    expect(changedLines("", "{}\n").map((l) => l.sign + l.text)).toEqual(["+{}", " "]);
  });
});

it("shortens home folders in WSL and Windows paths", () => {
  expect(shortPath(String.raw`\\wsl.localhost\Ubuntu\home\dev\.claude\skills\x\SKILL.md`)).toBe("~/.claude/skills/x/SKILL.md");
  expect(shortPath(String.raw`C:\Users\dev\.claude\skills\x\SKILL.md`)).toBe("~/.claude/skills/x/SKILL.md");
});
