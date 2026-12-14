import { describe, expect, it } from "vitest";
import { quickCommands } from "./quick";

describe("quickCommands", () => {
  it("the 6 most recent, newest first", () => {
    expect(quickCommands(["/a", "/b", "/c", "/d", "/e", "/f", "/g"])).toEqual(["/a", "/b", "/c", "/d", "/e", "/f"]);
  });
  it("tops up with the defaults when fewer were used, without repeats", () => {
    expect(quickCommands(["/clear", "/deploy"])).toEqual(["/clear", "/deploy", "/usage", "/compact", "/context", "/model"]);
  });
  it("defaults when nothing was used yet", () => {
    expect(quickCommands([])).toEqual(["/usage", "/compact", "/context", "/model", "/clear", "/rewind"]);
  });
});
