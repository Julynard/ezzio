import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, onPtyExit, onPtyOutput, onTabsChanged, type TabInfo } from "../api";
import { AccountsProvider } from "../accounts/context";
import { Toasts } from "../ui/Toasts";
import { QuickSwitch } from "../theme/QuickSwitch";
import { entry, useTermTitles } from "./host";
import type { Tab } from "./tabs";
import { TerminalView } from "./TerminalView";
import "../fonts";
import "../styles.css";

const toTab = (t: TabInfo): Tab => ({ id: t.id, sessionId: t.session_id, title: t.title, alive: t.alive, exitCode: t.exit_code, skip: t.skip_permissions, configDir: t.config_dir, tool: !!t.tool });

// One session in its own window (?window=tab&id=N), dragged out of the
// Sessions strip. Closing the window puts it back there, still running.
export function TabWindow({ id }: { id: number }) {
  const [tab, setTab] = useState<Tab | null>(null);
  const [gone, setGone] = useState(false);
  useEffect(() => {
    const e = entry(id);
    // Output from now on waits until the earlier output has been written.
    let ready = false;
    const pending: string[] = [];
    const subs = [
      onPtyOutput((tid, data) => { if (tid !== id) return; if (ready) e.term.write(data); else pending.push(data); }),
      onPtyExit((tid, code) => { if (tid === id) setTab((t) => (t ? { ...t, alive: false, exitCode: code } : t)); }),
      onTabsChanged(() => load()),
    ];
    const load = () => api.listTabs().then((all) => {
      const t = all.find((x) => x.id === id);
      if (t) setTab(toTab(t)); else setGone(true);
    });
    load();
    api.tabBacklog(id).then((b) => {
      e.term.write(b);
      for (const d of pending.splice(0)) e.term.write(d);
      ready = true;
    });
    return () => { subs.forEach((p) => p.then((off) => off())); };
  }, [id]);

  const named = useTermTitles().get(id);
  useEffect(() => { if (tab) document.title = `${named ?? tab.title} · Ezzio`; }, [tab?.title, named]);
  const closeWindow = () => getCurrentWindow().close();

  if (gone) return <div className="screen"><p className="meta">This session's tab was closed.</p><button className="btn" onClick={closeWindow}>Close window</button></div>;
  if (!tab) return null;
  return (
    <AccountsProvider>
      <div className="app">
        <TerminalView tab={tab} visible
          onClose={async () => { await api.closeTab(tab.id); closeWindow(); }}
          onResume={async () => {
            if (!tab.sessionId) return;
            await api.closeTab(tab.id);
            await api.openTab({ kind: "Resume", session_id: tab.sessionId }, 120, 32);
            closeWindow();
          }}
          onViewed={() => { if (tab.sessionId) api.markRead(tab.sessionId).catch(() => {}); }}
          onSearchAll={() => {}} />
        <Toasts />
        <QuickSwitch />
      </div>
    </AccountsProvider>
  );
}
