// Looks for a newer Ezzio on GitHub Releases once at start. Installing is the
// person's choice: it closes Ezzio and the Claude Code sessions open in it.
import { check, type Update } from "@tauri-apps/plugin-updater";
import { api } from "./api";
import { notify } from "./ui/notify";

export function checkForUpdate() {
  // Builds run with `tauri dev` have nothing to update.
  if (!import.meta.env.PROD) return;
  check().then((u) => {
    if (u) notify(`Ezzio ${u.version} is available. Installing closes Ezzio and its open sessions; it starts again by itself.`, "ok", { label: "Install", run: () => install(u) });
  }, () => {}); // offline, or no release yet: try again next start
}

async function install(u: Update) {
  try {
    notify(`Downloading Ezzio ${u.version}…`);
    await u.download();
    const tabs = await api.listTabs().catch(() => []);
    await Promise.all(tabs.map((t) => api.closeTab(t.id).catch(() => {})));
    await u.install();
  } catch (err) {
    notify(`Couldn't update Ezzio: ${String(err)}`, "error");
  }
}
