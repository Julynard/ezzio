import { describe, expect, it } from "vitest";
import type { NumberedUnread, SessionRow } from "../api";
import { popoverSections } from "./sections";

const unread = (n: number, id: string, title: string): NumberedUnread => ({
  n, entry: { session_id: id, title, project: "shop", account_org: null, stopped_at: "2026-12-01T10:00:00Z" },
});

const row = (id: string, over: Partial<SessionRow> = {}): SessionRow => ({
  id, title: id, project: "shop", cwd: null, last_activity: "2026-12-01T10:00:00Z", started_at: null, org_ids: [], prompts: 1,
  running: false, from_archive: false, gone: false, ai_title: null, archived: false, pinned: false, hidden: false,
  group_ids: [], background: [], unread_n: null, ...over,
});

describe("popoverSections", () => {
  it("numbers finished sessions oldest first, as the tray badge does", () => {
    const s = popoverSections([unread(2, "b", "Second"), unread(1, "a", "First")], []);
    expect(s.finished.map((f) => `${f.n} · ${f.title} is done`)).toEqual(["1 · First is done", "2 · Second is done"]);
  });
  it("lists running and pinned sessions once each, running first", () => {
    const rows = [row("p", { pinned: true }), row("r", { running: true }), row("rp", { running: true, pinned: true }), row("x")];
    expect(popoverSections([], rows).active.map((r) => r.id)).toEqual(["r", "rp", "p"]);
  });
  it("leaves out hidden sessions and those already listed as finished", () => {
    const rows = [row("h", { pinned: true, hidden: true }), row("a", { pinned: true })];
    expect(popoverSections([unread(1, "a", "A")], rows).active).toEqual([]);
  });
});
