import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api, onPtyExit, onQuitRequested, onTabsChanged, onTrustAnswered, onTrustRemembered, onUnreadChanged, type TabInfo, type TrustEvent } from "./api";
import { notify } from "./ui/notify";
import { checkForUpdate } from "./update";
import { ErrorBoundary } from "./ui/ErrorBoundary";
import { CloseTabDialog } from "./term/CloseTabDialog";
import "./fonts";
import { Hub } from "./hub/Hub";
import { AccountsProvider } from "./accounts/context";
import { AddAccountDialog } from "./accounts/AddAccountDialog";
import { Files } from "./files/Files";
import { Projects } from "./projects/Projects";
import { Skills, type SkillFocus } from "./skills/Skills";
import type { OnlySessions } from "./hub/model";
import { Connect } from "./screens/Connect";
import { Setup } from "./screens/Setup";
import { Header } from "./shell/Header";
import "./styles.css";
import { Toasts } from "./ui/Toasts";
import { TermContext } from "./term/context";
import { dispose, entry, setMuted, startListening } from "./term/host";
import { NewSession } from "./term/NewSession";
import { SessionTabs } from "./term/SessionTabs";
import { QuickSwitch } from "./theme/QuickSwitch";
import { UpdatedBanner } from "./ui/UpdatedBanner";
import { QuitDialog } from "./term/QuitDialog";
import { closeTab, markExited, openOrFocus, type Tab, type TabTarget } from "./term/tabs";
import { TerminalView } from "./term/TerminalView";
import { sessionsToMarkRead } from "./term/keys";

export type View = "sessions" | "projects" | "files" | "skills" | "settings" | number;

const toTab = (t: TabInfo): Tab => ({ id: t.id, sessionId: t.session_id, title: t.title, alive: t.alive, exitCode: t.exit_code, skip: t.skip_permissions, configDir: t.config_dir, popped: !!t.popped, tool: !!t.tool });

export default function App() {
  const [view, setView] = useState<View>("sessions");
  // First-run setup stands in for the Sessions view until finished.
  const [setupDone, setSetupDone] = useState<boolean | null>(null);
  const [setupStep, setSetupStep] = useState(0);
  useEffect(() => { api.setupState().then((s) => setSetupDone(s.setup_done), () => setSetupDone(true)); }, []);
  const [query, setQuery] = useState("");
  const [skillQuery, setSkillQuery] = useState("");
  const [fileQuery, setFileQuery] = useState("");
  const [projectQuery, setProjectQuery] = useState("");
  // Files of one session, when asked for from it. `at` makes each ask new.
  const [fileSession, setFileSession] = useState<{ id: string; at: number } | null>(null);
  const [skillFocus, setSkillFocus] = useState<SkillFocus | null>(null);
  // Sessions that used one skill, when asked for from the Skills tab.
  const [only, setOnly] = useState<OnlySessions | null>(null);
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [newOpen, setNewOpen] = useState(false);
  const [quitAsk, setQuitAsk] = useState(false);
  const [closeAsk, setCloseAsk] = useState<Tab | null>(null);
  const [error, setError] = useState("");
  const [dropOver, setDropOver] = useState(false);
  const [focusId, setFocusId] = useState<{ id: string; at: number } | null>(null);
  const [addAccount, setAddAccount] = useState(false);
  // Sessions whose turn finished: their tabs show orange.
  const [waiting, setWaiting] = useState<Set<string>>(new Set());
  const searchRef = useRef<HTMLInputElement | null>(null);
  const tabsRef = useRef<Tab[]>([]);
  tabsRef.current = tabs;
  const viewRef = useRef<View>("sessions");
  viewRef.current = view;

  useEffect(() => {
    startListening();
    checkForUpdate();
    api.listTabs().then((l) => setTabs(l.map(toTab)));
    api.listUnread().then((all) => setWaiting(new Set(all.map((u) => u.entry.session_id))), () => {});
    const subs = [
      onPtyExit((id, code) => setTabs((t) => markExited(t, id, code))),
      onTabsChanged(() => api.listTabs().then((l) => setTabs(l.map(toTab)))),
      onQuitRequested(() => setQuitAsk(true)),
      // A turn that finishes in the tab you are looking at is read at once.
      onUnreadChanged((all) => {
        setWaiting(new Set(all.map((u) => u.entry.session_id)));
        const v = viewRef.current;
        const shown = typeof v === "number" ? tabsRef.current.find((t) => t.id === v)?.sessionId ?? null : null;
        for (const id of sessionsToMarkRead(all.map((u) => u.entry.session_id), shown, document.hasFocus())) {
          api.markRead(id).catch(() => {});
        }
      }),
    ];
    // Files dropped from Explorer onto a terminal tab: their paths are typed into the prompt.
    const dropSub = getCurrentWebview().onDragDropEvent((e) => {
      const v = viewRef.current;
      const onTab = typeof v === "number" && tabsRef.current.some((t) => t.id === v && t.alive);
      if (e.payload.type === "over" || e.payload.type === "enter") setDropOver(onTab);
      else if (e.payload.type === "leave") setDropOver(false);
      else if (e.payload.type === "drop") {
        setDropOver(false);
        if (onTab && e.payload.paths.length) api.typeDroppedPaths(v as number, e.payload.paths).catch((err) => setError(String(err)));
      }
    });
    subs.push(dropSub);
    // From the tray popover: show that session (its tab if open, else in the hub).
    subs.push(listen<string>("open-session", (e) => {
      showSession(e.payload);
      api.markRead(e.payload).catch(() => {});
    }));
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        // Projects, Files and Skills have their own search; elsewhere this searches sessions.
        if (viewRef.current !== "skills" && viewRef.current !== "files" && viewRef.current !== "projects") setView("sessions");
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); subs.forEach((p) => p.then((off) => off())); };
  }, []);

  // A tab shown in its own window leaves the strip until that window closes.
  useEffect(() => {
    for (const t of tabs) setMuted(t.id, !!t.popped);
    if (typeof view === "number" && tabs.find((t) => t.id === view)?.popped) setView("sessions");
  }, [tabs]);

  // Says when Ezzio answered or remembered Claude Code's "trust this folder"
  // question, with a way to undo it.
  useEffect(() => {
    const forget = (e: TrustEvent) => ({
      label: "Forget",
      run: () => api.forgetTrusted(e.config_dir, e.folder).then(() => notify(`Ezzio will ask you again about ${e.folder}.`), (err) => notify(String(err), "error")),
    });
    const subs = [
      onTrustAnswered((e) => notify(`Answered “Yes, I trust this folder” for ${e.folder}: you trusted it before.`, "ok", forget(e))),
      onTrustRemembered((e) => notify(`Ezzio will answer “Yes, I trust this folder” for ${e.folder} from now on.`, "ok", forget(e))),
    ];
    return () => { subs.forEach((p) => p.then((off) => off())); };
  }, []);

  const showSession = (id: string) => {
    const tab = tabsRef.current.find((t) => t.alive && t.sessionId === id);
    if (tab) { setView(tab.id); return; }
    setQuery("");
    setOnly(null);
    setView("sessions");
    setFocusId({ id, at: Date.now() });
  };

  const opening = useRef(new Set<string>());
  const open = async (target: TabTarget) => {
    setNewOpen(false);
    const key = target.kind === "Resume" ? target.session_id : null;
    if (key && opening.current.has(key)) return;
    const r = openOrFocus(tabsRef.current, typeof view === "number" ? view : null, target);
    if (!r.toOpen) { setView(r.active ?? "sessions"); return; }
    if (key) opening.current.add(key);
    try {
      // Start at the size the terminal area will have; the view refits right after.
      const info = await api.openTab(target, 120, 32);
      entry(info.id);
      setTabs((t) => (t.some((x) => x.id === info.id) ? t : [...t, toTab(info)]));
      setView(info.id);
      setError("");
    } catch (e) {
      setError(String(e));
    } finally {
      if (key) opening.current.delete(key);
    }
  };

  // A tab where Claude Code still runs asks first (window.confirm is blocked
  // in the app, so it closed without asking).
  const close = (id: number) => {
    const t = tabs.find((x) => x.id === id);
    if (t?.alive) setCloseAsk(t);
    else closeNow(id);
  };

  const closeNow = async (id: number) => {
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
    <AccountsProvider>
    <TermContext.Provider value={{ open, openSessions: tabs.filter((t) => t.alive && t.sessionId).map((t) => t.sessionId!), newSession: () => setNewOpen(true), openSettings: () => setView("settings"), showSession,
      showSessionsOf: (skill, ids) => { setQuery(""); setOnly({ label: skill, ids: new Set(ids) }); setView("sessions"); },
      showFiles: (id) => { setFileQuery(""); setFileSession({ id, at: Date.now() }); setView("files"); },
      showSkill: (name, org) => { setSkillQuery(""); setSkillFocus({ name, org, at: Date.now() }); setView("skills"); },
      addAccount: () => setAddAccount(true), resumeAs: async (sid, org) => {
      try {
        const { tab: info, note } = await api.resumeAsAccount(sid, org, 120, 32);
        if (note) setError(note);
        entry(info.id);
        setTabs((t) => (t.some((x) => x.id === info.id) ? t : [...t, toTab(info)]));
        setView(info.id);
      } catch (e) { setError(String(e)); }
    } }}>
      <div className="app">
        <Header view={view} onView={(v) => { if (v === "skills") setSkillFocus(null); if (v === "files") setFileSession(null); setView(v); }} searchRef={searchRef}
          query={view === "skills" ? skillQuery : view === "files" ? fileQuery : view === "projects" ? projectQuery : query}
          onQuery={(q) => { if (view === "skills") setSkillQuery(q); else if (view === "files") setFileQuery(q); else if (view === "projects") setProjectQuery(q); else { setQuery(q); if (q) setView("sessions"); } }}
          tabs={tabs} waiting={tabs.some((t) => t.alive && !!t.sessionId && waiting.has(t.sessionId))} />
        {(view === "sessions" || typeof view === "number") && (
          <SessionTabs tabs={tabs.filter((t) => !t.popped)} view={view} waiting={waiting} onView={setView} onClose={close} onNew={() => setNewOpen(true)} onOpen={open}
            onPopout={(id, x, y) => api.popoutTab(id, x, y).catch((e) => setError(String(e)))} />
        )}
        {setupDone !== null && <UpdatedBanner newHere={!setupDone} />}
        {error && <div className="banner-error" role="alert">{error}<button className="linkish" onClick={() => setError("")}>Dismiss</button></div>}
        {view === "sessions" && setupDone === true && <ErrorBoundary key="hub" name="Sessions"><Hub query={query} focus={focusId} only={only} onClearOnly={() => setOnly(null)} /></ErrorBoundary>}
        {view === "sessions" && setupDone === false && <ErrorBoundary key="setup" name="Setup"><Setup step={setupStep} onStep={setSetupStep} onDone={() => setSetupDone(true)} /></ErrorBoundary>}
        {view === "projects" && <ErrorBoundary key="projects" name="Projects"><Projects query={projectQuery} /></ErrorBoundary>}
        {view === "files" && <ErrorBoundary key="files" name="Files, photos & links"><Files key={fileSession?.at} query={fileQuery} session={fileSession?.id ?? null} /></ErrorBoundary>}
        {view === "skills" && <ErrorBoundary key="skills" name="Skills"><Skills query={skillQuery} focus={skillFocus} /></ErrorBoundary>}
        {view === "settings" && <ErrorBoundary key="settings" name="Settings"><Connect /></ErrorBoundary>}
        {tabs.map((t) => (
          <TerminalView key={t.id} tab={t} visible={view === t.id} onClose={() => close(t.id)} onResume={() => resume(t)}
            onViewed={() => { if (t.sessionId) api.markRead(t.sessionId).catch(() => {}); }}
            onSearchAll={(text) => { setQuery(text); setView("sessions"); }} />
        ))}
        {dropOver && <div className="drop-hint">Drop to type the file's path into the prompt</div>}
        {newOpen && <ErrorBoundary name="New session"><NewSession onStart={open} onCancel={() => setNewOpen(false)} /></ErrorBoundary>}
        <Toasts />
        <QuickSwitch />
        {closeAsk && (
          <CloseTabDialog title={closeAsk.title} tool={closeAsk.tool} onKeep={() => setCloseAsk(null)}
            onClose={() => { const id = closeAsk.id; setCloseAsk(null); closeNow(id); }} />
        )}
        {quitAsk && <QuitDialog running={tabs.filter((t) => t.alive).length} onCancel={() => setQuitAsk(false)} />}
        {addAccount && (
          <AddAccountDialog onCancel={() => setAddAccount(false)}
            onDone={(dir) => { setAddAccount(false); open({ kind: "New", config_dir: dir, cwd: null }); }} />
        )}
      </div>
    </TermContext.Provider>
    </AccountsProvider>
  );
}
