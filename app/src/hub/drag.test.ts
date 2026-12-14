import { describe, expect, it } from "vitest";
import { dragStarted } from "./drag";

describe("dragStarted", () => {
  it("a click that barely moves is still a click", () => {
    expect(dragStarted({ x: 10, y: 10 }, { x: 13, y: 12 })).toBe(false);
  });
  it("moving 6 px or more starts a drag", () => {
    expect(dragStarted({ x: 10, y: 10 }, { x: 16, y: 10 })).toBe(true);
    expect(dragStarted({ x: 10, y: 10 }, { x: 10, y: 3 })).toBe(true);
  });
});
