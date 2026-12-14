import { describe, expect, it } from "vitest";
import type { Turn } from "../api";
import { highlight, turnsMatching } from "./find";

const turns: Turn[] = [
  { prompt: { kind: "prompt", text: "Fix the Login page", images: 0, at: null }, items: [{ kind: "reply", text: "Done." }] },
  { prompt: { kind: "prompt", text: "run tests", images: 0, at: null }, items: [{ kind: "command", command: "npm test -- login", exit: 0, failed: false }] },
  { prompt: null, items: [{ kind: "reply", text: "All 48 tests passed" }] },
];

describe("turnsMatching", () => {
  it("turns_matching_finds_prompt_reply_and_command", () => {
    expect(turnsMatching(turns, "login")).toEqual([0, 1]);
    expect(turnsMatching(turns, "passed")).toEqual([2]);
  });
  it("turns_matching_ignores_case", () => {
    expect(turnsMatching(turns, "LOGIN PAGE")).toEqual([0]);
  });
  it("empty query matches every turn", () => {
    expect(turnsMatching(turns, "  ")).toEqual([0, 1, 2]);
  });
});

describe("highlight", () => {
  it("highlight_splits_all_hits", () => {
    expect(highlight("a test and a TEST", "test")).toEqual([
      { text: "a ", hit: false },
      { text: "test", hit: true },
      { text: " and a ", hit: false },
      { text: "TEST", hit: true },
    ]);
  });
  it("no query, one plain part", () => {
    expect(highlight("abc", "")).toEqual([{ text: "abc", hit: false }]);
  });
});
