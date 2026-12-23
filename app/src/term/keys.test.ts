import { describe, expect, it } from "vitest";
import { canOpenInTerminal, handledByEzzio, keyAction, sessionsToMarkRead } from "./keys";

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

describe("handledByEzzio", () => {
  const report = (code: number, end = "M") => `\x1b[<${code};10;5${end}`;
  it("keeps right-clicks: Ezzio pastes, so Claude must not paste too", () => {
    expect(handledByEzzio(report(2), false)).toBe(true);
    expect(handledByEzzio(report(2, "m"), false)).toBe(true);
  });
  it("keeps Ctrl+click on a web link, press and release", () => {
    expect(handledByEzzio(report(16), true)).toBe(true);
    expect(handledByEzzio(report(16, "m"), true)).toBe(true);
  });
  it("passes everything else to Claude", () => {
    expect(handledByEzzio(report(16), false)).toBe(false); // Ctrl+click on a file path
    expect(handledByEzzio(report(0), true)).toBe(false); // plain click
    expect(handledByEzzio(report(35), true)).toBe(false); // moving
    expect(handledByEzzio(report(64), false)).toBe(false); // wheel
    expect(handledByEzzio(report(66), false)).toBe(false); // sideways wheel
    expect(handledByEzzio("\x16", true)).toBe(false);
    expect(handledByEzzio("\x1b[200~hi\x1b[201~", true)).toBe(false);
  });
});
