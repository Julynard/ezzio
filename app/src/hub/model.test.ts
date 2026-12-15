import { describe, expect, it } from "vitest";
import { dateLabel, groupByDate, groupSkills, narrowRows, sortRows, filterCounts, filterRows, orgBadge, projectCounts, statusLabel, type HubRow } from "./model";

const row = (id: string, over: Partial<HubRow> = {}): HubRow => ({
  id,
  title: id,
  aiTitle: null,
  project: "shop",
  lastActivity: null,
  startedAt: null,
  orgIds: [],
  status: "done",
  unreadN: null,
  pinned: false,
  archived: false,
  hidden: false,
  groupIds: [],
  background: 0,
  ...over,
});

const rows: HubRow[] = [
  row("running", { status: "running", project: "web" }),
  row("unread", { status: "unread", unreadN: 1, groupIds: [2] }),
  row("pinned", { pinned: true, groupIds: [2, 3], background: 2 }),
  row("gone", { status: "gone" }),
  row("archived", { archived: true }),
  row("hidden", { hidden: true }),
];

describe("filterCounts", () => {
  it("counts each filter, keeping archived and hidden out of the others", () => {
    expect(filterCounts(rows)).toEqual({
      all: 4, running: 1, unread: 1, background: 1, pinned: 1, gone: 1, archived: 1, hidden: 1,
    });
  });
});

describe("filterRows", () => {
  it("all excludes archived and hidden", () => {
    expect(filterRows(rows, "all", null, null).map((r) => r.id)).toEqual(["running", "unread", "pinned", "gone"]);
  });
  it("background shows sessions with work still running in the background", () => {
    expect(filterRows(rows, "background", null, null).map((r) => r.id)).toEqual(["pinned"]);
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

import { nextSelection } from "./model";

describe("nextSelection", () => {
  const order = ["a", "b", "c", "d", "e"];
  it("a plain click selects only that row and sets the anchor", () => {
    expect(nextSelection({ ids: ["a", "b"], anchor: "a" }, "c", "single", order)).toEqual({ ids: ["c"], anchor: "c" });
  });
  it("ctrl-click toggles a row", () => {
    expect(nextSelection({ ids: ["a"], anchor: "a" }, "c", "toggle", order)).toEqual({ ids: ["a", "c"], anchor: "c" });
    expect(nextSelection({ ids: ["a", "c"], anchor: "c" }, "a", "toggle", order)).toEqual({ ids: ["c"], anchor: "a" });
  });
  it("shift-click selects the range from the anchor, in list order", () => {
    expect(nextSelection({ ids: ["b"], anchor: "b" }, "d", "range", order)).toEqual({ ids: ["b", "c", "d"], anchor: "b" });
    expect(nextSelection({ ids: ["d"], anchor: "d" }, "b", "range", order)).toEqual({ ids: ["b", "c", "d"], anchor: "d" });
  });
  it("shift-click with no anchor acts like a plain click", () => {
    expect(nextSelection({ ids: [], anchor: null }, "c", "range", order)).toEqual({ ids: ["c"], anchor: "c" });
  });
});

import { deleteOutcome, deleteWhere } from "./model";

describe("deleteWhere", () => {
  const base = { linux_distros: [], recycle_bin: false, running: [], archive_only: 0 };
  it("names the Linux trash for WSL files", () => {
    expect(deleteWhere({ ...base, linux_distros: ["Ubuntu"] })).toBe(
      "Moves the transcript to the Linux trash in Ubuntu (~/.local/share/Trash). You can restore it from there.",
    );
  });
  it("says when Ezzio's own copy is deleted for good", () => {
    expect(deleteWhere({ ...base, archive_only: 1 })).toBe(
      "Claude Code already deleted this transcript; Ezzio's saved copy will be deleted for good.",
    );
  });
  it("names both in a mixed selection", () => {
    expect(deleteWhere({ ...base, linux_distros: ["Ubuntu"], archive_only: 2 })).toBe(
      "Moves the transcript to the Linux trash in Ubuntu (~/.local/share/Trash). You can restore it from there. " +
        "2 sessions exist only as Ezzio's saved copy; those copies will be deleted for good.",
    );
  });
});

describe("deleteOutcome", () => {
  it("closes on full success", () => {
    expect(deleteOutcome({ deleted: ["a"], refused_running: [], failed: [] })).toEqual({ close: true, message: "" });
  });
  it("stays open and explains a partial failure", () => {
    expect(deleteOutcome({ deleted: ["a"], refused_running: ["b"], failed: [["c", "No home folder"]] })).toEqual({
      close: false,
      message: "Deleted 1. Couldn't delete 1: No home folder. 1 running, not deleted.",
    });
  });
});

import { recentProjects } from "./model";

describe("recentProjects", () => {
  it("orders projects by their latest session, with counts", () => {
    const r = [
      row("1", { project: "old", lastActivity: "2026-12-01T10:00:00Z" }),
      row("2", { project: "new", lastActivity: "2026-12-14T10:00:00Z" }),
      row("3", { project: "old", lastActivity: "2026-12-02T10:00:00Z" }),
      row("4", { project: "mid", lastActivity: "2026-12-10T10:00:00Z" }),
      row("5", { project: "none", lastActivity: null }),
    ];
    expect(recentProjects(r)).toEqual([
      { project: "new", count: 1 },
      { project: "mid", count: 1 },
      { project: "old", count: 2 },
      { project: "none", count: 1 },
    ]);
  });
});

describe("date groups", () => {
  // A Wednesday, local time.
  const now = new Date(2026, 11, 16, 15, 0);
  const at = (y: number, m: number, d: number, h = 12) => new Date(y, m - 1, d, h).toISOString();

  it("names today, yesterday, weeks from Monday, then months", () => {
    expect(dateLabel(at(2026, 12, 16, 0), now)).toBe("Today");
    expect(dateLabel(at(2026, 12, 15, 23), now)).toBe("Yesterday");
    expect(dateLabel(at(2026, 12, 14, 0), now)).toBe("This week");
    expect(dateLabel(at(2026, 12, 13, 23), now)).toBe("Last week");
    expect(dateLabel(at(2026, 12, 7, 0), now)).toBe("Last week");
    expect(dateLabel(at(2026, 12, 6, 23), now)).toBe("December");
    expect(dateLabel(at(2026, 10, 30), now)).toBe("October");
    expect(dateLabel(at(2025, 12, 30), now)).toBe("December 2025");
    expect(dateLabel(null, now)).toBe("No date");
  });
  it("on a Monday, Sunday is Yesterday and not Last week", () => {
    expect(dateLabel(at(2026, 12, 13), new Date(2026, 11, 14, 9))).toBe("Yesterday");
  });
  it("sorts by the chosen date, undated last, and groups in that order", () => {
    const list = [
      row("none"),
      row("old-but-used", { startedAt: at(2026, 10, 1), lastActivity: at(2026, 12, 16) }),
      row("new", { startedAt: at(2026, 12, 15), lastActivity: at(2026, 12, 15) }),
    ];
    expect(sortRows(list, "updated").map((r) => r.id)).toEqual(["old-but-used", "new", "none"]);
    const created = sortRows(list, "created");
    expect(created.map((r) => r.id)).toEqual(["new", "old-but-used", "none"]);
    expect(groupByDate(created, "created", now).map((g) => [g.label, g.rows.length])).toEqual([["Yesterday", 1], ["October", 1], ["No date", 1]]);
  });
  it("narrows by account and by time", () => {
    const list = [
      row("a", { orgIds: ["w"], lastActivity: at(2026, 12, 16) }),
      row("b", { orgIds: ["p"], lastActivity: at(2026, 12, 10) }),
      row("c", { orgIds: ["w", "p"], lastActivity: at(2026, 12, 9) }),
      row("d", { orgIds: ["w"] }),
    ];
    const ids = (org: string | null, when: "any" | "today" | "7d" | "30d") => narrowRows(list, { org, when }, "updated", now).map((r) => r.id);
    expect(ids(null, "any")).toEqual(["a", "b", "c", "d"]);
    expect(ids("w", "any")).toEqual(["a", "c", "d"]);
    expect(ids(null, "today")).toEqual(["a"]);
    expect(ids(null, "7d")).toEqual(["a", "b"]);
    expect(ids("p", "30d")).toEqual(["b", "c"]);
  });
});

describe("groupSkills", () => {
  it("puts a plugin's skills together and the rest last", () => {
    expect(groupSkills(["superpowers:brainstorming", "logo-design:logo-design", "superpowers:writing-plans", "deploy", "superpowers:brainstorming"])).toEqual([
      { plugin: "superpowers", skills: ["brainstorming", "writing-plans"] },
      { plugin: null, skills: ["logo-design", "deploy"] },
    ]);
  });
});
