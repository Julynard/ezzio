// Usage: node shot.mjs <out.png> [view]   (Vite on 1420; made-up data only)
import { chromium } from "playwright-core";
import { readFileSync } from "node:fs";
const [out, view = "sessions"] = process.argv.slice(2);
const b = await chromium.launch({ channel: "msedge" });
const p = await b.newPage({ viewport: { width: 1440, height: 860 }, deviceScaleFactor: 1 });
const errs = []; p.on("pageerror", (e) => errs.push(e.message));
await p.addInitScript({ content: readFileSync(new URL("./demo-stub.js", import.meta.url), "utf8") });
await p.goto("http://localhost:1420/"); await p.waitForSelector(".row"); await p.waitForTimeout(800);
await p.screenshot({ path: out });
console.log("errs:", errs.slice(0, 3), "unknown:", await p.evaluate(() => [...(window.__unknown || [])].join(",")));
await b.close();
