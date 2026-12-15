import { describe, expect, it } from "vitest";
import { fileExt, groupLinks, isText, linkTitle, narrowFiles, NO_FILTERS, siteOf, sizeText, type FileRow, type LinkRow, type SessionInfo } from "./model";

const now = new Date(2026, 11, 15, 12);
const file = (id: number, session_id: string, over: Partial<FileRow> = {}): FileRow => ({
  id, session_id, kind: "photo", name: "a.png", origin: null, size: 1, added: 0, removed: 0, message: "", at: now.toISOString(), group_ids: [], why: null, locked: false, ...over,
});
const info = (over: Partial<SessionInfo> = {}): SessionInfo => ({ title: "t", project: "shop", orgIds: ["w"], hidden: false, groupIds: [], ...over });
const sessions = new Map([["a", info()], ["b", info({ orgIds: ["p"], project: "web", groupIds: [7] })], ["h", info({ hidden: true })]]);

describe("narrowFiles", () => {
  const rows = [file(1, "a", { group_ids: [7] }), file(2, "b", { at: new Date(2026, 11, 8).toISOString() }), file(3, "h"), file(4, "deleted")];
  const ids = (f: Partial<typeof NO_FILTERS>) => narrowFiles(rows, { ...NO_FILTERS, ...f }, sessions, now).map((r) => r.id);
  it("leaves out hidden sessions and keeps files of deleted ones", () => expect(ids({})).toEqual([1, 2, 4]));
  it("filters by account, project, session and time", () => {
    expect(ids({ org: "w" })).toEqual([1]);
    expect(ids({ project: "web" })).toEqual([2]);
    expect(ids({ session: "deleted" })).toEqual([4]);
    expect(ids({ when: "7d" })).toEqual([1, 4]);
  });
  it("finds a group's files by their own group or their session's", () => expect(ids({ group: 7 })).toEqual([1, 2]));
});

describe("links", () => {
  const link = (url: string, session_id = "a", title = ""): LinkRow => ({ session_id, url, title, source: "claude", at: null });
  it("reads titles from GitHub and GitLab addresses", () => {
    expect(linkTitle(link("https://github.com/acme/shop/pull/12"))).toBe("Pull request #12 · acme/shop");
    expect(linkTitle(link("https://gitlab.com/acme/shop/-/merge_requests/3"))).toBe("Merge request #3 · acme/shop");
    expect(linkTitle(link("https://github.com/acme/shop/"))).toBe("acme/shop");
    expect(linkTitle(link("https://a.dev/x/"))).toBe("a.dev/x");
    expect(linkTitle(link("https://a.dev", "a", "Guide"))).toBe("Guide");
  });
  it("names sites by their real host", () => {
    expect(siteOf("https://claude.ai/artifact/1")).toBe("Claude artifacts");
    expect(siteOf("https://github.com.evil.dev/x")).toBe("Docs & articles");
  });
  it("lists each address once, big sites first, the rest last", () => {
    const g = groupLinks([link("https://x.dev"), link("https://y.dev"), link("https://z.dev"), link("https://github.com/a/b", "b"), link("https://www.github.com/a/b/", "a", "Repo")]);
    expect(g.map((s) => [s.site, s.links.length])).toEqual([["GitHub", 1], ["Docs & articles", 3]]);
    expect(g[0].links[0]).toMatchObject({ sessions: ["b", "a"], title: "Repo" });
  });
});

it("says sizes and knows text files", () => {
  expect([sizeText(12), sizeText(5329), sizeText(18_313_931)]).toEqual(["12 bytes", "5 KB", "17.5 MB"]);
  expect(isText(file(1, "a", { kind: "doc", origin: "/x/notes.md" }))).toBe(true);
  expect(isText(file(1, "a", { kind: "doc", name: "plan.pdf" }))).toBe(false);
});

describe("fileExt", () => {
  it("short extensions", () => {
    expect(fileExt("menu.test.ts")).toBe(".ts");
    expect(fileExt("0006_plan_period.sql")).toBe(".sql");
    expect(fileExt("CLAUDE.md")).toBe(".md");
  });
  it("none", () => {
    expect(fileExt("Dockerfile")).toBe("");
    expect(fileExt(".gitignore")).toBe("");
    expect(fileExt("Pasted text")).toBe("");
    expect(fileExt("a.verylongextension")).toBe("");
  });
});
