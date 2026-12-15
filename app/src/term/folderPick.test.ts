import { describe, expect, it } from "vitest";
import { defaultParent, homeOf, isTypedPath, pickProjects } from "./folderPick";

describe("homeOf", () => {
  it("WSL account folder", () => expect(homeOf("\\\\wsl.localhost\\Ubuntu\\home\\me\\.claude-work")).toBe("/home/me"));
  it("WSL root", () => expect(homeOf("\\\\wsl$\\Ubuntu\\root\\.claude")).toBe("/root"));
  it("Windows", () => expect(homeOf("C:\\Users\\me\\.claude")).toBe("C:\\Users\\me"));
});

describe("defaultParent", () => {
  it("most common parent inside home", () => {
    expect(defaultParent(["/home/me/repos/a", "/home/me/personal/x", "/home/me/repos/b", "/home/me"], "/home/me")).toBe("/home/me/repos");
  });
  it("newest wins a tie", () => expect(defaultParent(["/home/me/p/a", "/home/me/r/b"], "/home/me")).toBe("/home/me/p"));
  it("home when nothing fits", () => expect(defaultParent(["/home/me", "/srv/x"], "/home/me")).toBe("/home/me"));
  it("the account's folder rule wins", () => {
    expect(defaultParent(["/home/me/personal/a", "/home/me/personal/b"], "/home/me", ["/home/me/repos"])).toBe("/home/me/repos");
  });
  it("of several rules, the one holding most projects", () => {
    expect(defaultParent(["/home/me/b/x", "/home/me/b/y", "/home/me/a/z"], "/home/me", ["/home/me/a", "/home/me/b"])).toBe("/home/me/b");
  });
  it("never a folder ruled for another account", () => {
    expect(defaultParent(["/home/me/repos/a", "/home/me/repos/b", "/home/me/personal/c"], "/home/me", [], ["/home/me/repos"])).toBe("/home/me/personal");
  });
  it("Windows paths", () => expect(defaultParent(["C:\\Users\\me\\dev\\a"], "C:\\Users\\me")).toBe("C:\\Users\\me\\dev"));
});

describe("isTypedPath", () => {
  it("paths", () => ["/x", "~/x", "~", "C:\\x", "d:/x"].forEach((t) => expect(isTypedPath(t)).toBe(true)));
  it("words", () => ["shop", "", " ", "my/x"].forEach((t) => expect(isTypedPath(t)).toBe(false)));
});

describe("pickProjects", () => {
  const list = [
    { path: "/home/me/repos/web", name: "web" },
    { path: "/home/me/repos/web", name: "web" },
    { path: "/home/me/shop", name: "shop" },
  ];
  it("each folder once", () => expect(pickProjects(list, "").map((p) => p.path)).toEqual(["/home/me/repos/web", "/home/me/shop"]));
  it("filters by name or path", () => expect(pickProjects(list, "SHO").map((p) => p.name)).toEqual(["shop"]));
  it("the same path in two places shows twice", () => {
    const two = [{ path: "/home/me/x", name: "x", place: "Ubuntu" }, { path: "/home/me/x", name: "x", place: "Debian" }];
    expect(pickProjects(two, "").length).toBe(2);
  });
  it("a typed path filters nothing out by name", () => expect(pickProjects(list, "/home/me/repos").map((p) => p.name)).toEqual(["web"]));
});
