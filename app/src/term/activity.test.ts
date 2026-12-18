import { describe, expect, it } from "vitest";
import { BUSY_MS, ECHO_MS, REDRAW_MS, fresh, isBusy, noteOutput, quiet } from "./activity";

describe("activity", () => {
  it("a new tab is idle", () => {
    expect(isBusy(fresh(), 1000)).toBe(false);
  });
  it("output makes a tab busy until it goes quiet", () => {
    const a = fresh();
    expect(noteOutput(a, 1000)).toBe(true);
    expect(isBusy(a, 1000 + BUSY_MS - 1)).toBe(true);
    expect(isBusy(a, 1000 + BUSY_MS)).toBe(false);
  });
  it("the echo of a typed key doesn't count", () => {
    const a = fresh();
    quiet(a, 1000, ECHO_MS);
    expect(noteOutput(a, 1000 + ECHO_MS - 1)).toBe(false);
    expect(isBusy(a, 1000 + ECHO_MS)).toBe(false);
  });
  it("the redraw after a resize doesn't count, output after it does", () => {
    const a = fresh();
    quiet(a, 1000, REDRAW_MS);
    quiet(a, 1100, ECHO_MS); // a shorter quiet doesn't cut the longer one
    expect(noteOutput(a, 1000 + REDRAW_MS - 1)).toBe(false);
    expect(noteOutput(a, 1000 + REDRAW_MS)).toBe(true);
    expect(isBusy(a, 1000 + REDRAW_MS + 10)).toBe(true);
  });
  it("a working tab stays busy while the person types", () => {
    const a = fresh();
    noteOutput(a, 1000);
    quiet(a, 1100, ECHO_MS);
    expect(noteOutput(a, 1200)).toBe(false); // echo
    expect(noteOutput(a, 1100 + ECHO_MS)).toBe(true); // the spinner again
    expect(isBusy(a, 1000 + BUSY_MS + 50)).toBe(true);
  });
});
