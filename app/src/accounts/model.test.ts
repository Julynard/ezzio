import { describe, expect, it } from "vitest";
import { badgeColors, newSessionDir, type Account } from "./model";

const acct = (org: string, over: Partial<Account> = {}): Account => ({
  org, name: org, color: "#5B8DEF", letter: org[0].toUpperCase(), login_dir: `/h/.claude-${org}`, extra_dirs: [], is_default: false, ...over,
});

describe("badgeColors", () => {
  it("uses the colour as border and text, a dark tint behind", () => {
    expect(badgeColors("#5B8DEF")).toEqual({ fg: "#5B8DEF", border: "#5B8DEF", bg: "#5B8DEF26" });
  });
});

describe("newSessionDir", () => {
  const accounts = [acct("p", { is_default: true }), acct("w"), acct("old", { login_dir: null })];
  it("the chosen account's folder", () => {
    expect(newSessionDir(accounts, "w")).toBe("/h/.claude-w");
  });
  it("the default when nothing is chosen", () => {
    expect(newSessionDir(accounts, null)).toBe("/h/.claude-p");
  });
  it("nothing for an account without a login", () => {
    expect(newSessionDir(accounts, "old")).toBeNull();
  });
});
