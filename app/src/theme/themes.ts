// The colour themes (docs/design: "Themes" screens). A theme names the colours
// people see most; derive() works out the rest from those. `ezzio-dark` is the
// original look, so its other colours are given exactly (EZZIO_DARK_REST).
export type Kind = "dark" | "light";
type Base = {
  bg: string; header: string; pane: string; panel: string; sel: string; rowsel: string;
  line: string; line2: string; rowline: string;
  text: string; strong: string; soft: string; muted: string; dim: string;
  /** Waiting, unread, Ezzio's own orange: readable as text in this theme. */
  orange: string; blue: string; ok: string; bad: string; yellow: string; magenta: string; cyan: string;
  primary: string; onprimary: string; okbg: string; okline: string; paste: string; doc: string;
};
type Rest = {
  onorange: string; gone: string; edge: string; card: string; ticked: string; tag: string; off: string;
  infobg: string; infoline: string; infotext: string;
  goodbg: string; goodtext: string; add: string;
  badbg: string; badline: string; badtext: string; hot: string;
  warn: string; warnbg: string; warnline: string; full: string;
  photo: string; edited: string; idoc: string; ipaste: string; iedited: string;
};
export type Colors = Base & Rest;
export type Theme = { id: string; name: string; kind: Kind; note: string; colors: Colors };

// Mixes two #rrggbb colours: `part` (0 to 1) of a, the rest b.
export function mix(a: string, b: string, part: number): string {
  const n = (h: string, i: number) => parseInt(h.slice(i, i + 2), 16);
  return `#${[1, 3, 5].map((i) => Math.round(n(a, i) * part + n(b, i) * (1 - part)).toString(16).padStart(2, "0")).join("")}`;
}

function derive(b: Base, kind: Kind): Colors {
  const tint = (c: string, part: number) => mix(c, b.bg, part);
  return {
    ...b,
    onorange: kind === "dark" ? "#1a1208" : "#ffffff",
    gone: mix(b.dim, b.bg, 0.6), edge: mix(b.dim, b.line2, 0.35), card: mix(b.pane, b.panel, 0.55), ticked: mix(b.rowsel, b.bg, 0.6), tag: b.panel, off: mix(b.dim, b.line2, 0.35),
    infobg: tint(b.blue, 0.14), infoline: tint(b.blue, 0.35), infotext: b.blue,
    goodbg: b.okbg, goodtext: b.ok, add: b.ok,
    badbg: tint(b.bad, 0.14), badline: tint(b.bad, 0.4), badtext: b.bad, hot: b.bad,
    warn: b.yellow, warnbg: tint(b.yellow, 0.12), warnline: tint(b.yellow, 0.35), full: b.yellow,
    photo: tint(b.blue, 0.18), edited: tint(b.yellow, 0.16), idoc: b.magenta, ipaste: b.ok, iedited: b.yellow,
  };
}

const EZZIO_DARK_REST: Rest = {
  onorange: "#1a1208", gone: "#5a606b", edge: "#3a4252", card: "#161a20", ticked: "#181d28", tag: "#1e232c", off: "#3a404b",
  infobg: "#16233f", infoline: "#2c3a55", infotext: "#b9ceff",
  goodbg: "#12301f", goodtext: "#a7e8c9", add: "#7fd6a4",
  badbg: "#3a1a1a", badline: "#6b2e2e", badtext: "#f5a3a3", hot: "#ff8a8d",
  warn: "#f5c08e", warnbg: "#2a1c12", warnline: "#5a3a1c", full: "#facc15",
  photo: "#1f2a3a", edited: "#33291f", idoc: "#b9a7e6", ipaste: "#8fc7a0", iedited: "#e0b35a",
};

const make = (id: string, name: string, kind: Kind, note: string, base: Base, rest?: Rest): Theme =>
  ({ id, name, kind, note, colors: rest ? { ...base, ...rest } : derive(base, kind) });

export const THEMES: Theme[] = [
  make("ezzio-dark", "Ezzio Dark", "dark", "The original look", {
    bg: "#0f1115", header: "#13161b", pane: "#12151a", panel: "#1a1e26", sel: "#222836", rowsel: "#1c2230",
    line: "#23272f", line2: "#2a2f39", rowline: "#1c2027",
    text: "#e6e8ec", strong: "#ffffff", soft: "#c9cdd4", muted: "#a9afba", dim: "#9097a3",
    orange: "#e8964a", blue: "#8fb4ff", ok: "#4cc38a", bad: "#f08c8c", yellow: "#f5c08e", magenta: "#c9a2ff", cyan: "#7fd3e0",
    primary: "#e6e8ec", onprimary: "#0f1115", okbg: "#14231c", okline: "#28503d", paste: "#23302a", doc: "#2a2433",
  }, EZZIO_DARK_REST),
  make("midnight", "Midnight", "dark", "Deep navy with electric blue", {
    bg: "#0a1020", header: "#0d1528", pane: "#0c1324", panel: "#131d36", sel: "#1d2c52", rowsel: "#162343",
    line: "#1b2747", line2: "#263560", rowline: "#141e38",
    text: "#e3eaff", strong: "#ffffff", soft: "#c3cfee", muted: "#a2b1d9", dim: "#8c9cc8",
    orange: "#f0a35c", blue: "#7cc7ff", ok: "#4fd6a5", bad: "#ff8f9c", yellow: "#ffd38a", magenta: "#b9a2ff", cyan: "#6fe0ee",
    primary: "#5cc8ff", onprimary: "#06121f", okbg: "#0c2530", okline: "#1c5560", paste: "#14304a", doc: "#272555",
  }),
  make("dusk", "Dusk", "dark", "Plum evening with soft pink", {
    bg: "#17111f", header: "#1c1526", pane: "#1a1323", panel: "#251c33", sel: "#3a2a4f", rowsel: "#2c2040",
    line: "#2e233f", line2: "#40315a", rowline: "#241a32",
    text: "#f1e9f8", strong: "#ffffff", soft: "#d9cbe6", muted: "#bba9cd", dim: "#a896bb",
    orange: "#f5a765", blue: "#d3a6ff", ok: "#6fd8a8", bad: "#ff94a0", yellow: "#ffcf96", magenta: "#e0a4ff", cyan: "#86d9e8",
    primary: "#ff9ccd", onprimary: "#2a0d1e", okbg: "#1b2a2c", okline: "#34605a", paste: "#2b3340", doc: "#46284f",
  }),
  make("evergreen", "Evergreen", "dark", "Forest shade with fresh mint", {
    bg: "#0c1512", header: "#101b17", pane: "#0e1815", panel: "#162621", sel: "#1f3b32", rowsel: "#193029",
    line: "#1c2e28", line2: "#294239", rowline: "#14231e",
    text: "#e2f0ea", strong: "#ffffff", soft: "#c1d6cd", muted: "#a0b9ae", dim: "#8aa59a",
    orange: "#eda35a", blue: "#7fdcc0", ok: "#66dc92", bad: "#f59a92", yellow: "#e9d08a", magenta: "#c8b0f5", cyan: "#7adcd8",
    primary: "#6fe3b1", onprimary: "#06180f", okbg: "#12291f", okline: "#2a5f48", paste: "#1f3c2e", doc: "#2c3440",
  }),
  make("ember", "Ember", "dark", "Warm charcoal with glowing coral", {
    bg: "#171210", header: "#1d1714", pane: "#1a1412", panel: "#28201c", sel: "#44302a", rowsel: "#332621",
    line: "#30261f", line2: "#46382f", rowline: "#261d19",
    text: "#f5ebe4", strong: "#ffffff", soft: "#dccdc2", muted: "#c0ada0", dim: "#ae9a8d",
    orange: "#f2a65a", blue: "#ffb08a", ok: "#8fd08a", bad: "#ff9a94", yellow: "#f8cc7c", magenta: "#e3aee0", cyan: "#93d3cf",
    primary: "#ff9270", onprimary: "#2a0f06", okbg: "#202818", okline: "#47602f", paste: "#303422", doc: "#46282c",
  }),
  make("ezzio-light", "Ezzio Light", "light", "Clean white with Ezzio orange", {
    bg: "#ffffff", header: "#f6f7f9", pane: "#f9fafb", panel: "#eef0f4", sel: "#dfe4ee", rowsel: "#e9eefa",
    line: "#dfe2e8", line2: "#cbd0da", rowline: "#eceef2",
    text: "#1b1f27", strong: "#0c0f14", soft: "#353b47", muted: "#4b5260", dim: "#586070",
    orange: "#a04a0a", blue: "#1f55c4", ok: "#11693f", bad: "#b3262e", yellow: "#84500a", magenta: "#7a35b8", cyan: "#0b6474",
    primary: "#1b1f27", onprimary: "#ffffff", okbg: "#e5f5ec", okline: "#a9d9bf", paste: "#dcebe2", doc: "#e7e0f1",
  }),
  make("frost", "Frost", "light", "Cool blue-grey, easy by day", {
    bg: "#eff3f9", header: "#e4eaf3", pane: "#e9eef6", panel: "#dde5f0", sel: "#c5d4ea", rowsel: "#d5e1f3",
    line: "#d0dae8", line2: "#b5c3d8", rowline: "#dfe6f0",
    text: "#16233a", strong: "#0a1426", soft: "#2b3a55", muted: "#3d4d6a", dim: "#46566f",
    orange: "#8a4006", blue: "#0f52a3", ok: "#0a5c3a", bad: "#a31d2b", yellow: "#74450a", magenta: "#6a2fa8", cyan: "#0a5768",
    primary: "#0f5fae", onprimary: "#ffffff", okbg: "#d5ecdf", okline: "#93c9ae", paste: "#cfe3dc", doc: "#d9d6ee",
  }),
  make("high-contrast", "High Contrast", "dark", "Strongest text and clear borders", {
    bg: "#000000", header: "#000000", pane: "#000000", panel: "#0d0d0d", sel: "#1a3a6b", rowsel: "#12294d",
    line: "#6b7280", line2: "#8b93a1", rowline: "#4b5563",
    text: "#ffffff", strong: "#ffffff", soft: "#f1f3f5", muted: "#e0e4ea", dim: "#d0d5dd",
    orange: "#ffb366", blue: "#8ecbff", ok: "#5cff9d", bad: "#ff9d9d", yellow: "#ffe066", magenta: "#e2b3ff", cyan: "#7deeff",
    primary: "#ffd400", onprimary: "#000000", okbg: "#002b14", okline: "#5cff9d", paste: "#0b3320", doc: "#2e1a4d",
  }),
];

export const byId = (id: string): Theme | undefined => THEMES.find((t) => t.id === id);

// The terminal's colours. Programs that colour text themselves (Claude Code
// has a theme of its own) may assume a dark background: `contrast` makes the
// terminal darken or lighten such text until it can be read.
export function terminal(t: Theme) {
  const c = t.colors;
  if (t.id === "ezzio-dark") {
    return {
      contrast: 1,
      theme: {
        background: "#0F1115", foreground: "#E6E8EC", cursor: "#E8964A", selectionBackground: "#2A3550",
        black: "#1A1E26", red: "#F08C8C", green: "#7FD6A4", yellow: "#F5C08E", blue: "#8FB4FF", magenta: "#C9A2FF", cyan: "#7FD3E0", white: "#C9CDD4",
        brightBlack: "#5A606B", brightRed: "#F5A3A3", brightGreen: "#A7E8C9", brightYellow: "#FACC15",
        brightBlue: "#B9CEFF", brightMagenta: "#E2C6FF", brightCyan: "#A6E6EF", brightWhite: "#FFFFFF",
      },
    };
  }
  const bright = (x: string) => mix(x, c.strong, 0.7);
  return {
    contrast: t.id === "high-contrast" ? 7 : t.kind === "light" ? 4.5 : 1,
    theme: {
      background: c.bg, foreground: c.text, cursor: c.orange, selectionBackground: c.sel,
      black: t.kind === "dark" ? c.panel : c.text, red: c.bad, green: c.ok, yellow: c.yellow, blue: c.blue, magenta: c.magenta, cyan: c.cyan,
      white: t.kind === "dark" ? c.soft : c.line2,
      brightBlack: c.dim, brightRed: bright(c.bad), brightGreen: bright(c.ok), brightYellow: bright(c.yellow),
      brightBlue: bright(c.blue), brightMagenta: bright(c.magenta), brightCyan: bright(c.cyan), brightWhite: t.kind === "dark" ? "#ffffff" : c.panel,
    },
  };
}
