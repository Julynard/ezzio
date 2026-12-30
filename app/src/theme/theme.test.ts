// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { ACCOUNT_COLORS } from "../accounts/model";
import { findThemes, isThemeKey, step } from "./pick";
import { DEFAULT, parseChoice, resolve, withTheme } from "./store";
import { byId, mix, terminal, THEMES } from "./themes";

const lum = (h: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

describe("every theme", () => {
  it.each(THEMES)("$name is readable", ({ colors: c, kind }) => {
    const pairs: [string, string, string][] = [];
    const on = (name: string, fg: string, ...grounds: string[]) => grounds.forEach((g) => pairs.push([name, fg, g]));
    for (const k of ["text", "soft", "muted", "dim"] as const) on(k, c[k], c.bg, c.header, c.pane, c.panel, c.card, c.rowsel, c.sel);
    for (const k of ["orange", "blue", "ok", "add", "bad", "badtext", "hot", "full", "warn", "iedited"] as const) on(k, c[k], c.bg, c.pane, c.panel, c.card);
    on("strong", c.strong, c.sel, c.panel);
    on("primary", c.onprimary, c.primary); on("onorange", c.onorange, c.orange);
    on("info", c.infotext, c.infobg, c.rowsel); on("good", c.goodtext, c.goodbg); on("bad", c.badtext, c.badbg); on("warn", c.warn, c.warnbg);
    on("toast", c.text, c.okbg, c.badbg, c.warnbg); on("link in banner", c.blue, c.okbg, c.badbg);
    on("icon", c.idoc, c.doc); on("icon", c.ipaste, c.paste); on("icon", c.iedited, c.edited);
    // Account colours as text: ink() darkens them in light themes.
    for (const a of ACCOUNT_COLORS) on(`account ${a}`, kind === "light" ? mix(a, "#000000", 0.46) : a, c.bg, c.pane, c.panel);
    const low = pairs.map(([n, f, g]) => `${n} ${f} on ${g}: ${contrast(f, g).toFixed(2)}`).filter((_, i) => contrast(pairs[i][1], pairs[i][2]) < 4.5);
    expect(low).toEqual([]);
  });
  it.each(THEMES)("$name has a readable terminal", (t) => {
    const { theme } = terminal(t);
    for (const k of ["foreground", "red", "green", "yellow", "blue", "magenta", "cyan"] as const) expect(contrast(theme[k], theme.background), k).toBeGreaterThanOrEqual(4.5);
  });
  it("defines every colour the styles use", () => {
    const css: string = readFileSync("src/styles.css", "utf8");
    expect(css.length).toBeGreaterThan(10_000);
    const own = new Set([...css.matchAll(/^\s*--(\w+):/gm)].map((m) => m[1]));
    const used = new Set([...css.matchAll(/var\(--(\w+)/g)].map((m) => m[1]).filter((n) => !own.has(n)));
    for (const t of THEMES) expect([...used].filter((n) => !(n in t.colors)), t.name).toEqual([]);
  });
});

describe("the saved choice", () => {
  it("is Ezzio Dark until something is picked, or when the value is damaged", () => {
    for (const raw of [null, "", "{", "null", "7", '{"mode":"x","one":"no-such-theme"}']) expect(parseChoice(raw)).toEqual(DEFAULT);
    expect(resolve(DEFAULT, false).id).toBe("ezzio-dark");
  });
  it("keeps a light theme out of the dark place", () => {
    expect(parseChoice('{"mode":"match","light":"dusk","dark":"frost"}')).toEqual({ ...DEFAULT, mode: "match" });
  });
  it("follows Windows only when asked", () => {
    const c = { mode: "match", one: "ember", light: "frost", dark: "dusk" } as const;
    expect([resolve(c, true).id, resolve(c, false).id]).toEqual(["dusk", "frost"]);
    expect(resolve({ ...c, mode: "one" }, false).id).toBe("ember");
  });
  it("puts a picked theme in the place of its kind", () => {
    expect(withTheme({ ...DEFAULT, mode: "match" }, byId("frost")!)).toEqual({ ...DEFAULT, mode: "match", light: "frost" });
    expect(withTheme(DEFAULT, byId("frost")!).one).toBe("frost");
  });
});

describe("the quick switch", () => {
  it("finds by name and goes round with the arrows", () => {
    expect(findThemes(THEMES, " EZZIO ").map((t) => t.id)).toEqual(["ezzio-dark", "ezzio-light"]);
    expect(step(THEMES, THEMES[0].id, -1)).toBe(THEMES[THEMES.length - 1].id);
    expect(step(findThemes(THEMES, "ezzio"), "dusk", 1)).toBe("ezzio-dark");
    expect(step([], "dusk", 1)).toBe("dusk");
  });
  it("opens with Ctrl+Alt+T, not with AltGr+T", () => {
    const key = { ctrlKey: true, altKey: true, shiftKey: false, metaKey: false, code: "KeyT" };
    expect(isThemeKey(key)).toBe(true);
    expect(isThemeKey({ ...key, getModifierState: (k) => k === "AltGraph" })).toBe(false);
    expect(isThemeKey({ ...key, altKey: false })).toBe(false);
  });
});
