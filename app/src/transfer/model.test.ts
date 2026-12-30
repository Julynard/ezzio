import { describe, expect, it } from "vitest";
import { changeText, exportName, importable, orgsPicked, pickOrg, sections, startingPicks, toggle, type Item, type PlanItem } from "./model";

const item = (id: string, org: string | null, kind: Item["kind"] = "skill"): Item => ({ id, kind, label: id, dir: ".claude", org, files: 1, bytes: 1 });
const plan = (states: PlanItem["files"][number]["state"][], problem: string | null = null, kind: PlanItem["kind"] = "skill"): PlanItem =>
  ({ id: "x", kind, label: "x", dir: ".claude", problem, fingerprint: "f", files: states.map((state) => ({ path: "p", state, before: null, after: null })) });

describe("picking what to export", () => {
  it("ticks everything when there is one account", () => {
    expect([...startingPicks([item("a", "me"), item("b", null)])]).toEqual(["a", "b"]);
  });
  it("ticks nothing until an account is picked when there are more", () => {
    expect(startingPicks([item("a", "me"), item("b", "shop"), item("c", null)]).size).toBe(0);
  });
  it("ticks and unticks one account's items only", () => {
    const items = [item("a", "me"), item("b", "shop"), item("c", null)];
    const on = pickOrg(new Set(["c"]), items, "me", true);
    expect([...on].sort()).toEqual(["a", "c"]);
    expect([...pickOrg(on, items, "me", false)]).toEqual(["c"]);
  });
  it("sends only the accounts that have something ticked", () => {
    const items = [item("a", "me"), item("b", "shop"), item("c", null)];
    expect(orgsPicked(new Set(["a", "c"]), items)).toEqual(["me"]);
  });
  it("toggles without changing the old set", () => {
    const s = new Set(["a"]);
    expect([...toggle(s, "a")]).toEqual([]);
    expect([...toggle(s, "b")]).toEqual(["a", "b"]);
    expect(s.size).toBe(1);
  });
});

describe("showing items", () => {
  it("groups them and leaves out empty headings", () => {
    expect(sections([item("a", null, "memory"), item("b", null, "settings")]).map((s) => s.title)).toEqual(["Instructions and settings", "Memories, by project"]);
  });
  it("says what an import changes", () => {
    expect(changeText(plan(["new", "new", "replace", "same"]))).toBe("2 new, 1 replaced");
    expect(changeText(plan(["replace"], null, "settings"))).toBe("1 changed");
    expect(changeText(plan(["same"]))).toBe("Already the same");
    expect(changeText(plan(["new"], "It is a link."))).toBe("It is a link.");
  });
  it("offers only items that change something and can", () => {
    expect([plan(["new"]), plan(["same"]), plan(["new"], "no")].map(importable)).toEqual([true, false, false]);
  });
  it("names the file by date", () => {
    expect(exportName(new Date(2026, 0, 5))).toBe("ezzio-setup-2026-01-05.zip");
  });
});
