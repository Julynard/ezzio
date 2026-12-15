import { describe, expect, it } from "vitest";
import { matchOptions } from "./match";
import { act, closeToast, currentToasts, notify } from "./notify";

const opts = ["All projects", "shop-app", "shop-admin", "Finance App"].map((label) => ({ value: label, label }));
const found = (typed: string) => matchOptions(opts, typed).map((o) => o.label);

describe("matchOptions", () => {
  it("shows everything until something is typed", () => expect(found("  ")).toHaveLength(4));
  it("ignores case and needs every word", () => {
    expect(found("APP")).toEqual(["shop-app", "Finance App"]);
    expect(found("app shop")).toEqual(["shop-app"]);
    expect(found("nothing")).toEqual([]);
  });
});

describe("toasts", () => {
  it("reports success and failure, and keeps only the newest four", async () => {
    expect(await act(async () => {}, "Renamed")).toBe(true);
    expect(await act(() => Promise.reject("No disk"), "Renamed")).toBe(false);
    expect(currentToasts().map((t) => [t.text, t.tone])).toEqual([["Renamed", "ok"], ["No disk", "error"]]);
    closeToast(currentToasts()[0].id);
    for (const n of [1, 2, 3, 4]) notify(String(n));
    expect(currentToasts().map((t) => t.text)).toEqual(["1", "2", "3", "4"]);
  });
});
