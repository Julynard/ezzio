import { describe, expect, it } from "vitest";
import { badgeColors, newSessionDir, projectSessionDir, type Account } from "./model";

const acct = (org: string, over: Partial<Account> = {}): Account => ({
  org, name: org, color: "#5B8DEF", letter: org[0].toUpperCase(), login_dir: `/h/.claude-${org}`, extra_dirs: [], is_default: false, ...over,
});

describe("badgeColors", () => {
  it("uses the colour as border and text, a dark tint behind", () => {
    expect(badgeColors("#5B8DEF")).toEqual({ fg: "color-mix(in srgb, #5B8DEF var(--ink), #000)", border: "#5B8DEF", bg: "#5B8DEF26" });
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

describe("projectSessionDir", () => {
  const wsl = (d: string) => `\\\\wsl.localhost\\Ubuntu\\home\\sam\\${d}`;
  const accounts = [acct("w", { login_dir: wsl(".claude") }), acct("p", { login_dir: wsl(".claude-p"), is_default: true })];
  it("the default account, also when the sessions are kept in another account's folder", () => {
    expect(projectSessionDir(accounts, null, wsl(".claude"))).toBe(wsl(".claude-p"));
  });
  it("a folder rule wins over the default", () => {
    expect(projectSessionDir(accounts, "w", wsl(".claude-p"))).toBe(wsl(".claude"));
  });
  it("a rule for an account that isn't signed in falls back to the default", () => {
    expect(projectSessionDir([...accounts, acct("old", { login_dir: null })], "old", wsl(".claude"))).toBe(wsl(".claude-p"));
  });
  it("a project on Windows itself or in another distro stays there", () => {
    expect(projectSessionDir(accounts, null, "C:\\Users\\sam\\.claude")).toBe("C:\\Users\\sam\\.claude");
    const debian = "\\\\wsl$\\Debian\\home\\sam\\.claude";
    expect(projectSessionDir(accounts, null, debian)).toBe(debian);
  });
  it("both ways to write a WSL path are the same place", () => {
    expect(projectSessionDir(accounts, null, "\\\\wsl$\\Ubuntu\\home\\sam\\.claude")).toBe(wsl(".claude-p"));
  });
  it("without a default account, the project's own folder", () => {
    expect(projectSessionDir([acct("w")], null, "/h/.claude")).toBe("/h/.claude");
  });
});
