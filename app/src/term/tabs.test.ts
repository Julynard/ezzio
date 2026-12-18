import { describe, expect, it } from "vitest";
import { closeTab, markExited, openOrFocus, termTitle, type Tab } from "./tabs";

const tab = (id: number, sessionId: string | null = null): Tab => ({ id, sessionId, title: `t${id}`, alive: true, exitCode: null });

describe("openOrFocus", () => {
  it("open_same_session_focuses_existing_tab", () => {
    const tabs = [tab(1, "s1"), tab(2, "s2")];
    expect(openOrFocus(tabs, 2, { kind: "Resume", session_id: "s1" })).toEqual({ tabs, active: 1, toOpen: false });
  });
  it("new_session_always_opens", () => {
    const tabs = [tab(1, null)];
    expect(openOrFocus(tabs, 1, { kind: "New", config_dir: "c", cwd: null }).toOpen).toBe(true);
  });
  it("an exited tab of the same session does not count as open", () => {
    const tabs = [{ ...tab(1, "s1"), alive: false, exitCode: 0 }];
    expect(openOrFocus(tabs, 1, { kind: "Resume", session_id: "s1" }).toOpen).toBe(true);
  });
});

describe("closeTab", () => {
  const tabs = [tab(1), tab(2), tab(3)];
  it("close_moves_to_right_neighbour", () => {
    expect(closeTab(tabs, 2, 2)).toEqual({ tabs: [tab(1), tab(3)], active: 3 });
  });
  it("then left", () => {
    expect(closeTab(tabs, 3, 3)).toEqual({ tabs: [tab(1), tab(2)], active: 2 });
  });
  it("then the hub", () => {
    expect(closeTab([tab(1)], 1, 1)).toEqual({ tabs: [], active: null });
  });
  it("closing another tab keeps the active one", () => {
    expect(closeTab(tabs, 1, 3).active).toBe(1);
  });
});

describe("markExited", () => {
  it("exited_tab_keeps_its_place", () => {
    const out = markExited([tab(1), tab(2)], 1, 3);
    expect(out.map((t) => t.id)).toEqual([1, 2]);
    expect(out[0]).toMatchObject({ alive: false, exitCode: 3 });
  });
});

describe("termTitle", () => {
  it("drops Claude Code's spinner mark", () => {
    expect(termTitle("✳ Fix the login page")).toBe("Fix the login page");
    expect(termTitle("⠂ Fix the login page")).toBe("Fix the login page");
    expect(termTitle("✻  Add tab titles ")).toBe("Add tab titles");
  });
  it("says nothing for a blank title or Claude Code's own name", () => {
    expect(termTitle("")).toBe("");
    expect(termTitle("✳ ")).toBe("");
    expect(termTitle("✳ Claude Code")).toBe("");
  });
});
