import { describe, expect, it } from "vitest";
import { filterCounts, filterRows, orgBadge, projectCounts, statusLabel, type HubRow } from "./model";

const row = (id: string, over: Partial<HubRow> = {}): HubRow => ({
  id,
  title: id,
  aiTitle: null,
  project: "shop",
  lastActivity: null,
  orgIds: [],
  status: "done",
  unreadN: null,
  pinned: false,
  archived: false,
  hidden: false,
  groupIds: [],
  ...over,
});

const rows: HubRow[] = [
  row("running", { status: "running", project: "web" }),
  row("unread", { status: "unread", unreadN: 1, groupIds: [2] }),
  row("pinned", { pinned: true, groupIds: [2, 3] }),
  row("gone", { status: "gone" }),
  row("archived", { archived: true }),
  row("hidden", { hidden: true }),
];

describe("filterCounts", () => {
  it("counts each filter, keeping archived and hidden out of the others", () => {
    expect(filterCounts(rows)).toEqual({
      all: 4, running: 1, unread: 1, pinned: 1, gone: 1, archived: 1, hidden: 1,
    });
  });
});

describe("filterRows", () => {
  it("all excludes archived and hidden", () => {
    expect(filterRows(rows, "all", null, null).map((r) => r.id)).toEqual(["running", "unread", "pinned", "gone"]);
  });
  it("archived shows only archived rows", () => {
    expect(filterRows(rows, "archived", null, null).map((r) => r.id)).toEqual(["archived"]);
  });
  it("hidden shows only hidden rows", () => {
    expect(filterRows(rows, "hidden", null, null).map((r) => r.id)).toEqual(["hidden"]);
  });
  it("a group keeps only its members", () => {
    expect(filterRows(rows, "all", 2, null).map((r) => r.id)).toEqual(["unread", "pinned"]);
  });
  it("a project keeps only that project", () => {
    expect(filterRows(rows, "all", null, "web").map((r) => r.id)).toEqual(["running"]);
  });
});

describe("projectCounts", () => {
  it("orders by count, then name", () => {
    const r = [row("1", { project: "b" }), row("2", { project: "a" }), row("3", { project: "c" }), row("4", { project: "a" }), row("5", { project: "b" })];
    expect(projectCounts(r)).toEqual([
      { project: "a", count: 2 },
      { project: "b", count: 2 },
      { project: "c", count: 1 },
    ]);
  });
});

describe("orgBadge", () => {
  it("labels with the first 4 characters and keeps colours stable", () => {
    const a = orgBadge("f00dcafe-0000-0000-0000-000000000000");
    expect(a.label).toBe("f00d");
    expect(orgBadge("f00dcafe-0000-0000-0000-000000000000")).toEqual(a);
  });
});

describe("statusLabel", () => {
  it("uses the mockup wording", () => {
    expect(statusLabel("running")).toBe("Running");
    expect(statusLabel("unread")).toBe("Done · unread");
    expect(statusLabel("done")).toBe("Done");
    expect(statusLabel("gone")).toBe("Transcript deleted");
  });
});
