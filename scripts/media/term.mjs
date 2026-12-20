// Terminal view with three tabs: one working (dots), one waiting (orange), one idle.
// Usage: node term.mjs <out.png> [gifdir]   (Vite on 1420; made-up data only)
import { chromium } from "playwright-core";
import { readFileSync, mkdirSync } from "node:fs";
const [out, gifdir] = process.argv.slice(2);
const b = await chromium.launch({ channel: "msedge" });
const p = await b.newPage({ viewport: { width: 1440, height: 860 } });
const errs = []; p.on("pageerror", (e) => errs.push(e.message));
await p.addInitScript({ content: readFileSync(new URL("./demo-stub.js", import.meta.url), "utf8") });
await p.addInitScript(() => {
  const t = (id, sid, title) => ({ id, session_id: sid, title, alive: true, exit_code: null, skip_permissions: false, config_dir: "/home/sam/.claude", cwd: "/home/sam/code", started_at: new Date().toISOString() });
  window.__demoTabs = [t(1, "s1", "Add dark mode to the settings page"), t(2, "s2", "Fix the flaky checkout test"), t(3, "s3", "Document the orders API")];
  window.__demoUnread = [{ n: 1, entry: { session_id: "s2", title: "Fix the flaky checkout test", project: "shop-web", account_org: "me", stopped_at: new Date().toISOString() } }];
  localStorage.setItem("ezzio.usageOpen", "1");
});
await p.goto("http://localhost:1420/"); await p.waitForSelector(".row");
await p.locator(".sesstabs .stab-open").first().click(); await p.waitForTimeout(1200);
const out1 = (d) => p.evaluate(([d]) => window.__emit("pty-output", { id: 1, data: d }), [d]);
const E = "\x1b[";
const dim = (s) => `${E}2m${s}${E}0m`, or = (s) => `${E}38;5;209m${s}${E}0m`, gr = (s) => `${E}32m${s}${E}0m`, rd = (s) => `${E}31m${s}${E}0m`, b1 = (s) => `${E}1m${s}${E}0m`;
await out1(`\x1b]0;\u2733 Add dark mode to the settings page\x07`);
await out1([
  "", `${dim(">")} Add a dark mode toggle to the settings page. Follow the existing theme tokens.`, "",
  `${or("\u23fa")} I'll look at how themes are set up first.`, "",
  `${or("\u23fa")} ${b1("Read")}(src/styles/tokens.css)`, `  ${dim("\u23bf  Read 64 lines")}`, "",
  `${or("\u23fa")} ${b1("Write")}(src/settings/ThemeToggle.tsx)`, `  ${dim("\u23bf  Wrote 48 lines")}`, "",
  `${or("\u23fa")} ${b1("Update")}(src/styles/tokens.css)`, `  ${dim("\u23bf  Updated with")} ${gr("22 additions")} ${dim("and")} ${rd("4 removals")}`, "",
  `${or("\u23fa")} ${b1("Bash")}(npm test -- settings)`, `  ${dim("\u23bf")}  ${gr("\u2713")} 18 passed ${dim("(1.9s)")}`, "",
  `${or("\u23fa")} Added a Dark mode switch under Settings \u2192 Appearance. It follows the`, `  system setting until you pick one, and all 18 settings tests pass.`, "",
  `${dim(">")} Nice. Can the toggle also show in the header?`, "",
].join("\r\n"));
const spin = ["\u00b7", "\u2722", "\u2733", "\u2736", "\u273b", "\u273d"];
const frame = async (i) => out1(`\r${E}2K${or(spin[i % spin.length])} ${or("Thinking\u2026")} ${dim(`(${3 + Math.floor(i / 5)}s \u00b7 esc to interrupt)`)}`);
await p.locator(".termview:visible .xterm-helper-textarea").blur().catch(() => {});
for (let i = 0; i < 8; i++) { await frame(i); await p.waitForTimeout(120); }
await p.screenshot({ path: out });
if (gifdir) {
  mkdirSync(gifdir, { recursive: true });
  const outN = (id, d) => p.evaluate(([id, d]) => window.__emit("pty-output", { id, data: d }), [id, d]);
  await out1(`${E}2J${E}H` + [
    "", `${dim(">")} Nice. Can the toggle also show in the header?`, "",
    `${or("\u23fa")} ${b1("Read")}(src/layout/Header.tsx)`, `  ${dim("\u23bf  Read 88 lines")}`, "", ""].join("\r\n"));
  const t0 = Date.now(); let i = 0, done = false; const times = [];
  while (Date.now() - t0 < 7000) {
    const t = Date.now() - t0;
    if (t < 3200) await frame(8 + i);
    else if (!done) { done = true; await out1(`\r${E}2K\r\n${or("\u23fa")} ${b1("Update")}(src/layout/Header.tsx)\r\n  ${dim("\u23bf  Updated with")} ${gr("12 additions")} ${dim("and")} ${rd("2 removals")}\r\n\r\n${or("\u23fa")} Done: a sun/moon button now sits next to your avatar in the header.\r\n\r\n${dim(">")} `); }
    if (t > 1500) await outN(3, "\x1b[s.\x1b[u");
    await p.screenshot({ path: `${gifdir}/f${String(i).padStart(3, "0")}.png`, clip: { x: 0, y: 64, width: 1140, height: 380 } });
    times.push(Date.now() - t0); i++;
  }
  (await import("node:fs")).writeFileSync(`${gifdir}/times.json`, JSON.stringify(times));
}
console.log("errs:", errs.slice(0, 3), "unknown:", await p.evaluate(() => [...(window.__unknown || [])].join(",")));
await b.close();
