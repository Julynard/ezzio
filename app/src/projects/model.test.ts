import { describe, expect, it } from "vitest";
import type { Project } from "../api";
import { accountText, aiText, repoName, filterProjects, hostCounts, hostOf, shortPath, statusText } from "./model";

const base: Project = {
  path: "/home/me/shop", name: "shop", folders: ["/home/me/shop"], config_dir: "c", place: "Ubuntu", last: null,
  probed: true, exists: true, git: true, url: "git@gh-me:me/shop.git",
  remote: { kind: "github", hostname: "github.com", path: "me/shop", account_key: "ssh:gh-me", account_name: "gh-me", how: "", web_url: null, pr_repo: null },
  branch: "main", upstream: true, ahead: 0, behind: 0, changed: 0, commits: 3,
  email: null, email_personal: null, label: null, mismatch: null, suggest_email: null,
  ai: [true, true, true, true, true], made: false, prs: null, prs_note: null,
};
const p = (o: Partial<Project>): Project => ({ ...base, ...o });

describe("statusText", () => {
  it("clean and up to date", () => expect(statusText(base)).toBe("Clean · up to date"));
  it("changes, ahead and behind", () => expect(statusText(p({ changed: 3, ahead: 2, behind: 1 }))).toBe("3 changed · ahead 2 · behind 1"));
  it("no upstream", () => expect(statusText(p({ changed: 1, upstream: false }))).toBe("1 changed · no upstream"));
  it("no remote", () => expect(statusText(p({ remote: null, url: null, commits: 14 }))).toBe("Git, but no remote · 14 commits"));
  it("no commits yet", () => expect(statusText(p({ remote: null, url: null, commits: null }))).toBe("Git, but no remote · no commits yet"));
  it("not git", () => expect(statusText(p({ git: false, remote: null }))).toBe("Not a git repository"));
  it("missing", () => expect(statusText(p({ exists: false }))).toBe("Folder not found"));
  it("not read yet", () => expect(statusText(p({ probed: false }))).toBe("Reading git…"));
});

describe("aiText", () => {
  it("all five", () => expect(aiText(base)).toBe("5 of 5 ✓"));
  it("some", () => expect(aiText(p({ ai: [false, true, true, false, false] }))).toBe("2 of 5"));
});

describe("hosts", () => {
  const list = [base, p({ path: "b", remote: { ...base.remote!, kind: "bitbucketserver" } }), p({ path: "c", remote: null }), p({ path: "d", remote: { ...base.remote!, kind: "other" } })];
  it("hostOf folds Bitbucket Server into Bitbucket", () => expect(hostOf(list[1])).toBe("bitbucket"));
  it("counts", () => expect(hostCounts(list)).toEqual({ all: 4, github: 1, gitlab: 0, bitbucket: 1, other: 1, none: 1 }));
  it("filters by host and text", () => {
    expect(filterProjects(list, "none", "").map((x) => x.path)).toEqual(["c"]);
    expect(filterProjects(list, "all", "MAIN").length).toBe(4);
    expect(filterProjects(list, "all", "b").map((x) => x.path)).toEqual(["b"]);
    expect(filterProjects(list, "all", "zzz").length).toBe(0);
  });
});

describe("text", () => {
  it("shortPath", () => {
    expect(shortPath("/home/me/shop")).toBe("~/shop");
    expect(shortPath("/root/x")).toBe("~/x");
    expect(shortPath("C:\\dev\\x")).toBe("C:\\dev\\x");
  });
  it("accountText", () => {
    expect(accountText(base)).toBe("me (gh-me)");
    expect(accountText(p({ remote: { ...base.remote!, account_name: "me" } }))).toBe("me");
    expect(accountText(p({ remote: null }))).toBe("Local git only");
    expect(accountText(p({ remote: null, git: false }))).toBe("No git yet");
  });
});

describe("repoName", () => {
  it("cleans a folder name into a repository name", () => {
    expect(repoName("My App")).toBe("My-App");
    expect(repoName("a'b (copy)")).toBe("a-b-copy");
    expect(repoName("shop")).toBe("shop");
    expect(repoName("...")).toBe("project");
  });
});
