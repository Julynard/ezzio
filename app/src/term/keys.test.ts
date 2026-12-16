import { describe, expect, it } from "vitest";
import { canOpenInTerminal, keyAction, sessionsToMarkRead } from "./keys";

const k = (code: string, ctrl = true, shift = false) => ({ type: "keydown", ctrlKey: ctrl, shiftKey: shift, metaKey: false, code });

describe("keyAction", () => {
  it("Ctrl+C copies when text is selected, else goes to Claude", () => {
    expect(keyAction(k("KeyC"), true)).toBe("copy");
    expect(keyAction(k("KeyC"), false)).toBe("pass");
  });
  it("Ctrl+Shift+C always copies", () => {
    expect(keyAction(k("KeyC", true, true), false)).toBe("copy");
  });
  it("uses key positions, so non-Latin layouts work", () => {
    expect(keyAction(k("KeyV"), false)).toBe("paste");
    expect(keyAction(k("Slash"), false)).toBe("palette");
    expect(keyAction(k("KeyF", true, true), false)).toBe("find");
  });
  it("Ctrl+Backspace and Ctrl+Delete delete a whole word", () => {
    expect(keyAction(k("Backspace"), false)).toBe("wordBack");
    expect(keyAction(k("Delete"), false)).toBe("wordForward");
    expect(keyAction(k("Backspace", false), false)).toBe("pass");
    expect(keyAction(k("Delete", false), false)).toBe("pass");
  });
  it("plain keys pass through", () => {
    expect(keyAction(k("KeyA", false), true)).toBe("pass");
    expect(keyAction({ ...k("KeyC"), type: "keyup" }, true)).toBe("pass");
  });
});

describe("sessionsToMarkRead", () => {
  it("marks the visible tab's session read while the window has focus", () => {
    expect(sessionsToMarkRead(["a", "b"], "b", true)).toEqual(["b"]);
  });
  it("not while the window is in the background", () => {
    expect(sessionsToMarkRead(["a", "b"], "b", false)).toEqual([]);
  });
  it("nothing when no tab is shown or it isn't unread", () => {
    expect(sessionsToMarkRead(["a"], null, true)).toEqual([]);
    expect(sessionsToMarkRead(["a"], "c", true)).toEqual([]);
  });
});

describe("canOpenInTerminal", () => {
  it("not for a session running in another terminal", () => {
    expect(canOpenInTerminal("running", false, false)).toBe(false);
    expect(canOpenInTerminal("running", true, false)).toBe(true);
  });
  it("not for deleted or archive-only sessions", () => {
    expect(canOpenInTerminal("gone", false, false)).toBe(false);
    expect(canOpenInTerminal("done", false, true)).toBe(false);
  });
  it("finished sessions can be opened", () => {
    expect(canOpenInTerminal("done", false, false)).toBe(true);
    expect(canOpenInTerminal("unread", false, false)).toBe(true);
  });
});
