import { choose, useTheme, withTheme } from "./store";
import { terminal, THEMES, type Theme } from "./themes";

// Settings › Appearance.
export function Appearance() {
  const { choice, theme } = useTheme();
  const match = choice.mode === "match";
  return (
    <section className="screen-section">
      <h2>Appearance</h2>
      <span className="meta">Pick a color theme. It changes every Ezzio window and the terminal right away. Press <span className="mono kbd">Ctrl Alt T</span> to switch from anywhere.</span>
      <div className="row">
        <div className="seg" role="group" aria-label="Theme mode">
          <button className={match ? "" : "on"} aria-pressed={!match} onClick={() => choose({ ...choice, mode: "one", one: match ? theme.id : choice.one })}>One theme</button>
          <button className={match ? "on" : ""} aria-pressed={match} onClick={() => choose({ ...choice, mode: "match", [theme.kind]: theme.id })}>Match Windows</button>
        </div>
        <span className="meta" role="status">{match ? "Pick one light and one dark theme. Ezzio follows the Windows setting." : `${theme.name} is in use.`}</span>
      </div>
      <div className="themegrid">
        {THEMES.map((t) => {
          const on = match ? choice[t.kind] === t.id : choice.one === t.id;
          return (
            <button key={t.id} className={on ? "themecard on" : "themecard"} aria-pressed={on} onClick={() => choose(withTheme(choice, t))}>
              <Shot t={t} />
              <span className="row-line"><strong>{t.name}</strong>{on && <span className="inuse">{!match ? "In use" : t.kind === "light" ? "By day" : "By night"}</span>}</span>
              <span className="meta">{t.note}</span>
            </button>
          );
        })}
      </div>
      <TerminalSample t={theme} />
      <span className="meta">Account colors stay yours, only darker on light themes so they are easy to read.</span>
    </section>
  );
}

function TerminalSample({ t }: { t: Theme }) {
  const c = terminal(t).theme;
  return (
    <div className="termsample" role="img" aria-label={`Terminal in ${t.name}`} style={{ background: c.background, color: c.foreground }}>
      <span style={{ color: c.brightBlack }}>Terminal in {t.name}</span>
      <span><span style={{ color: c.green }}>~/shop-web</span> <span style={{ color: c.blue }}>main</span> $ npm test</span>
      <span><span style={{ color: c.green }}>✓ 42 passed</span>  <span style={{ color: c.yellow }}>1 skipped</span>  <span style={{ color: c.red }}>0 failed</span></span>
      <span><span style={{ color: c.magenta }}>const</span> theme = <span style={{ color: c.cyan }}>"{t.id}"</span></span>
    </div>
  );
}

// A small picture of Ezzio in that theme.
function Shot({ t }: { t: Theme }) {
  const c = t.colors;
  const bar = (color: string, width: number | string) => <i style={{ background: color, width }} />;
  return (
    <span className="themeshot" aria-hidden="true" style={{ background: c.bg, borderColor: c.line2 }}>
      <span className="themeshot-top" style={{ background: c.header, borderColor: c.line }}>{bar(c.orange, 7)}{bar(c.text, 34)}{bar(c.dim, 24)}</span>
      <span className="themeshot-body">
        <span className="themeshot-side" style={{ background: c.pane, borderColor: c.line }}>{bar(c.orange, "100%")}{bar(c.dim, "80%")}{bar(c.dim, "60%")}</span>
        <span className="themeshot-main">
          <span className="themeshot-row" style={{ background: c.sel }}>{bar(c.text, "60%")}</span>
          {bar(c.soft, "75%")}{bar(c.blue, "50%")}
          <i style={{ background: c.primary, width: 38, height: 11 }} />
        </span>
      </span>
    </span>
  );
}
