import { useEffect, useRef, useState } from "react";
import { api, onPtyExit, onQuitRequested, onTabsChanged, type TabInfo } from "./api";
import "./fonts";
import { Hub } from "./hub/Hub";
import { Connect } from "./screens/Connect";
import { Header } from "./shell/Header";
import "./styles.css";
import { TermContext } from "./term/context";
import { dispose, entry, startListening } from "./term/host";
import { NewSession } from "./term/NewSession";
import { QuitDialog } from "./term/QuitDialog";
import { closeTab, markExited, openOrFocus, type Tab, type TabTarget } from "./term/tabs";
import { TerminalView } from "./term/TerminalView";

export type View = "sessions" | "settings" | number;

const toTab = (t: TabInfo): Tab => ({ id: t.id, sessionId: t.session_id, title: t.title, alive: t.alive, exitCode: t.exit_code, skip: t.skip_permissions, configDir: t.config_dir });

export default function App() {
  const [view, setView] = useState<View>("sessions");
  const [query, setQuery] = useState("");
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [newOpen, setNewOpen] = useState(false);
  const [quitAsk, setQuitAsk] = useState(false);
  const [error, setError] = useState("");
  const searchRef = useRef<HTMLInputElement | null>(null);
  const tabsRef = useRef<Tab[]>([]);
  tabsRef.current = tabs;

  useEffect(() => {
    startListening();
    api.listTabs().then((l) => setTabs(l.map(toTab)));
    const subs = [
      onPtyExit((id, code) => setTabs((t) => markExited(t, id, code))),
      onTabsChanged(() => api.listTabs().then((l) => setTabs(l.map(toTab)))),
      onQuitRequested(() => setQuitAsk(true)),
    ];
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setView("sessions");
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); subs.forEach((p) => p.then((off) => off())); };
  }, []);

  const open = async (target: TabTarget) => {
    setNewOpen(false);
    const r = openOrFocus(tabsRef.current, typeof view === "number" ? view : null, target);
    if (!r.toOpen) { setView(r.active ?? "sessions"); return; }
    try {
      // Start at the size the terminal area will have; the view refits right after.
      const info = await api.openTab(target, 120, 32);
      entry(info.id);
      setTabs((t) => (t.some((x) => x.id === info.id) ? t : [...t, toTab(info)]));
      setView(info.id);
      setError("");
    } catch (e) {
      setError(String(e));
    }
  };

  const close = async (id: number) => {
    const t = tabs.find((x) => x.id === id);
    if (t?.alive && !window.confirm(`Claude Code is still running in “${t.title}”. Close the tab and stop it?`)) return;
    await api.closeTab(id);
    dispose(id);
    const r = closeTab(tabs, typeof view === "number" ? view : null, id);
    setTabs(r.tabs);
    if (typeof view === "number" && view === id) setView(r.active ?? "sessions");
  };

  const resume = (t: Tab) => {
    if (!t.sessionId) return;
    api.closeTab(t.id).then(() => {
      dispose(t.id);
      setTabs((all) => all.filter((x) => x.id !== t.id));
      open({ kind: "Resume", session_id: t.sessionId! });
    });
  };

  return (
    <TermContext.Provider value={{ open }}>
      <div className="app">
        <Header view={view} onView={setView} query={query} onQuery={setQuery} searchRef={searchRef}
          tabs={tabs} onCloseTab={close} onNewSession={() => setNewOpen(true)} />
        {error && <div className="banner-error" role="alert">{error}<button className="linkish" onClick={() => setError("")}>Dismiss</button></div>}
        {view === "sessions" && <Hub query={query} />}
        {view === "settings" && <Connect />}
        {tabs.map((t) => (
          <TerminalView key={t.id} tab={t} visible={view === t.id} onClose={() => close(t.id)} onResume={() => resume(t)}
            onViewed={() => { if (t.sessionId) api.markRead(t.sessionId).catch(() => {}); }}
            onSearchAll={(text) => { setQuery(text); setView("sessions"); }} />
        ))}
        {newOpen && <NewSession onStart={open} onCancel={() => setNewOpen(false)} />}
        {quitAsk && <QuitDialog running={tabs.filter((t) => t.alive).length} onCancel={() => setQuitAsk(false)} />}
      </div>
    </TermContext.Provider>
  );
}
