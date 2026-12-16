// Builds the ezzio-hook helper and puts it where Tauri bundles helpers
// (externalBin): app/src-tauri/binaries/ezzio-hook-<target triple>[.exe].
// Run by tauri.conf.json before `tauri dev` and `tauri build`; Tauri then
// ships it next to Ezzio's own program as ezzio-hook.exe.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const release = process.env.TAURI_ENV_DEBUG === "false";
const triple = process.env.TAURI_ENV_TARGET_TRIPLE
  || execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/^host: (.+)$/m)[1];
const exe = triple.includes("windows") ? ".exe" : "";

execFileSync("cargo", ["build", "-p", "ezzio-hook", ...(release ? ["--release"] : [])], { cwd: root, stdio: "inherit" });
const out = join(root, "app", "src-tauri", "binaries");
mkdirSync(out, { recursive: true });
copyFileSync(join(root, "target", release ? "release" : "debug", `ezzio-hook${exe}`), join(out, `ezzio-hook-${triple}${exe}`));
console.log(`ezzio-hook staged for ${triple} (${release ? "release" : "debug"})`);
