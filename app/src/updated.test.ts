import { describe, expect, it } from "vitest";
import { releaseNotes, wasUpdated } from "./updated";

describe("the updated banner", () => {
  it("shows after the version changed", () => {
    expect(wasUpdated("0.1.3", "0.1.4", false)).toBe(true);
  });
  it("stays away once this version was seen", () => {
    expect(wasUpdated("0.1.4", "0.1.4", false)).toBe(false);
  });
  it("shows for someone coming from a version that didn't remember", () => {
    expect(wasUpdated(null, "0.1.4", false)).toBe(true);
  });
  it("doesn't greet a new install with an update", () => {
    expect(wasUpdated(null, "0.1.4", true)).toBe(false);
  });
  it("links to that version's own notes", () => {
    expect(releaseNotes("0.1.4")).toMatch(/\/releases\/tag\/v0\.1\.4$/);
  });
});
