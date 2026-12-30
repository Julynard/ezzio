import { describe, expect, it } from "vitest";
import { canInstall, missing, nextStep, type Found, type Machine } from "./model";

const all: Found = { root: false, apt: true, basics: true, claude: "2.1.0", node: "v24" };
const machine = (m: Partial<Machine> = {}): Machine =>
  ({ windows: true, distro: "Ubuntu", found: all, unsure: false, signed_in: true, commands: [], wsl_command: "", ...m });

describe("the next step", () => {
  it("goes from nothing at all to done", () => {
    expect(nextStep(machine({ distro: null, found: null, signed_in: false }))).toBe("wsl");
    expect(nextStep(machine({ found: { ...all, root: true, claude: null }, signed_in: false }))).toBe("user");
    expect(nextStep(machine({ found: { ...all, claude: null }, signed_in: false }))).toBe("tools");
    expect(nextStep(machine({ signed_in: false }))).toBe("signin");
    expect(nextStep(machine())).toBe("done");
  });
  it("never calls something missing when WSL gave no answer", () => {
    expect(nextStep(machine({ distro: null, found: null, unsure: true }))).toBe("unsure");
    expect(nextStep(machine({ found: null }))).toBe("unsure");
    expect(missing(machine({ found: null }))).toEqual([]);
  });
  it("doesn't push WSL on someone who uses Claude Code on Windows", () => {
    expect(nextStep(machine({ distro: null, found: null }))).toBe("done");
  });
  it("accepts root for someone already set up", () => {
    expect(nextStep(machine({ found: { ...all, root: true } }))).toBe("done");
  });
  it("offers nothing outside Windows", () => {
    expect(nextStep(machine({ windows: false }))).toBe("nothing");
  });
});

describe("installing", () => {
  const bare = machine({ found: { ...all, basics: false, claude: null, node: null } });
  it("lists what is missing in install order", () => {
    expect(missing(bare)).toEqual(["basics", "claude", "node"]);
  });
  it("needs curl and git before the rest", () => {
    expect(canInstall(bare, new Set(["claude"]))).toMatch(/curl and git too/);
    expect(canInstall(bare, new Set(["basics", "claude"]))).toBeNull();
    expect(canInstall(bare, new Set())).toMatch(/Tick something/);
  });
  it("says when it can't install curl and git", () => {
    expect(canInstall(machine({ found: { ...all, apt: false, basics: false } }), new Set(["basics"]))).toMatch(/apt-get/);
  });
});
