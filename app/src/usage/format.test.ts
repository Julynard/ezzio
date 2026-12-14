import { describe, expect, it } from "vitest";
import { asOfText, barTone, minutesText, skillBanner } from "./format";

describe("minutesText", () => {
  it("hours and minutes", () => {
    expect(minutesText(100)).toBe("1 h 40 min");
    expect(minutesText(120)).toBe("2 h");
    expect(minutesText(25)).toBe("25 min");
    expect(minutesText(0)).toBe("less than a minute");
  });
});

describe("asOfText", () => {
  const now = new Date("2026-12-01T12:00:00Z");
  it("relative age", () => {
    expect(asOfText("2026-12-01T11:59:40Z", now)).toBe("just now");
    expect(asOfText("2026-12-01T11:57:00Z", now)).toBe("3 min ago");
    expect(asOfText("2026-12-01T09:00:00Z", now)).toBe("3 h ago");
  });
});

describe("barTone", () => {
  it("ok, warn, hot", () => {
    expect(barTone(59)).toBe("ok");
    expect(barTone(60)).toBe("warn");
    expect(barTone(80)).toBe("hot");
  });
});

describe("skillBanner", () => {
  const now = new Date("2026-12-01T12:00:00Z");
  it("names the skill and when it started", () => {
    expect(skillBanner(["superpowers:brainstorming", "2026-12-01T11:58:00Z"], now)).toBe(
      "Using skill · superpowers:brainstorming · started 2 min ago",
    );
    expect(skillBanner(null, now)).toBeNull();
  });
});
