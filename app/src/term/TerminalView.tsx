import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { TranscriptPane } from "../hub/Detail";
import { CommandPalette } from "./CommandPalette";
import { FindBar, type Scope } from "./FindBar";
import { entry, resized, useTermTitles } from "./host";
import { keyAction } from "./keys";
import { QuickCommands } from "./QuickCommands";
import { UsagePanel } from "./UsagePanel";
import { useLive } from "../usage/useLive";
import { skillBanner } from "../usage/format";
import type { Tab } from "./tabs";

type Props = { tab: Tab; visible: boolean; onResume: () => void; onClose: () => void; onViewed: () => void; onSearchAll: (q: string) => void };

export function TerminalView({ tab, visible, onResume, onClose, onViewed, onSearchAll }: Props) {
  const box = useRef<HTMLDivElement | null>(null);
  const [view, setView] = useState<"terminal" | "transcript">("terminal");
  const [palette, setPalette] = useState(false);
  const [find, setFind] = useState(false);
  const [scope, setScope] = useState<Scope>("terminal");
  const [q, setQ] = useState("");
  // Plan usage and recent copies share a sidebar on the right; open or collapsed is remembered.
  const [usage, setUsageState] = useState(() => localStorage.getItem("ezzio.usageOpen") !== "0");
  const setUsage = (on: boolean) => { localStorage.setItem("ezzio.usageOpen", on ? "1" : "0"); setUsageState(on); };
  const status = useLive(() => api.tabStatus(tab.id), [tab.id, tab.sessionId], visible);
  const banner = skillBanner(status?.skill ?? null);
  const title = useTermTitles().get(tab.id) ?? tab.title;

  useEffect(() => {
    const e = entry(tab.id);
    if (box.current && !e.opened) {
      e.term.open(box.current);
      e.opened = true;
    } else if (box.current && e.term.element && e.term.element.parentElement !== box.current) {
      // Shown again after its screen was rebuilt (such as after "Try again"):
      // the terminal moves into the new box with its scrollback.
      box.current.appendChild(e.term.element);
    }
    // Ctrl+/ opens the command list instead of going to the terminal.
    e.term.attachCustomKeyEventHandler((ev) => {
      switch (keyAction(ev, e.term.hasSelection())) {
        case "copy":
          // Copy the selection instead of sending Ctrl+C (Claude's interrupt).
          if (e.term.hasSelection()) navigator.clipboard.writeText(e.term.getSelection()).catch(() => {});
          e.term.clearSelection();
          return false;
        case "paste":
          // The browser pastes (text, or an image Ezzio saves); xterm would also send ^V.
          return false;
        case "palette":
          if (!tab.tool) setPalette(true);
          return false;
        case "find":
          // Ctrl+Shift+F is Ezzio's find bar; Ctrl+F stays with the CLI.
          setFind(true);
          return false;
        case "wordBack":
          // Claude Code deletes the word before the cursor on Ctrl+W.
          e.term.input("\x17", true);
          return false;
        case "wordForward":
          // ...and the word after it on Alt+D.
          e.term.input("\x1bd", true);
          return false;
        default:
          return true;
      }
    });
    let timer: number | undefined;
    const refit = () => {
      clearTimeout(timer);
      // Wait for the resize to settle so Claude Code redraws once.
      timer = window.setTimeout(() => {
        if (!box.current || box.current.offsetWidth === 0) return;
        e.fit.fit();
        resized(tab.id);
        api.resizeTab(tab.id, e.term.cols, e.term.rows).catch(() => {});
      }, 100);
    };
    // A pasted image goes to Claude Code as its own image-paste key, so it
    // reads the clipboard itself and shows [Image #N], as in any terminal:
    // Ctrl+V in WSL, Alt+V for Claude Code on native Windows. The image is
    // kept in the session, where the Files tab finds it.
    const pasteImage = () => {
      const wsl = /^\\\\wsl/i.test(tab.configDir ?? "");
      api.writeTab(tab.id, wsl ? "\x16" : "\x1bv").catch((err) => e.term.write(`\r\n[Ezzio: couldn't paste the image: ${String(err)}]\r\n`));
    };
    const onPaste = (ev: ClipboardEvent) => {
      const image = [...(ev.clipboardData?.items ?? [])].some((i) => i.kind === "file" && i.type.startsWith("image/"));
      if (!image) return;
      ev.preventDefault();
      ev.stopPropagation();
      pasteImage();
    };
    // Right-click pastes, as in Windows Terminal: an image as above, text as
    // if typed with Ctrl+V (long text still shows as [Pasted text #N]).
    const onMenu = (ev: MouseEvent) => {
      ev.preventDefault();
      api.clipboardNow().then((c) => {
        if (c.image) pasteImage();
        else if (c.text) e.term.paste(c.text);
        e.term.focus();
      }, () => {});
    };
    box.current?.addEventListener("paste", onPaste, true);
    box.current?.addEventListener("contextmenu", onMenu);
    const ro = new ResizeObserver(refit);
    if (box.current) ro.observe(box.current);
    const el = box.current;
    return () => { ro.disconnect(); clearTimeout(timer); el?.removeEventListener("paste", onPaste, true); el?.removeEventListener("contextmenu", onMenu); };
  }, [tab.id]);

  // Types /compact and leaves Enter to the person: a half-written prompt must
  // not be sent by a click, and /compact can take instructions.
  const compact = () => {
    api.writeTab(tab.id, "/compact").catch(() => {});
    entry(tab.id).term.focus();
  };

  useEffect(() => {
    if (!visible) return;
    onViewed();
    if (view === "terminal") {
      const e = entry(tab.id);
      requestAnimationFrame(() => { resized(tab.id); e.fit.fit(); e.term.focus(); });
    }
  }, [visible, view, tab.sessionId]);

  return (
    <div className="termview" style={{ display: visible ? "flex" : "none" }}>
      <div className="termhead">
        <strong className="clip">{title}</strong>
        <div className="subtabs" role="tablist">
          <button role="tab" aria-selected={view === "terminal"} className={view === "terminal" ? "tab on" : "tab"} onClick={() => setView("terminal")}>Terminal</button>
          {tab.sessionId && (
            <button role="tab" aria-selected={view === "transcript"} className={view === "transcript" ? "tab on" : "tab"} onClick={() => setView("transcript")}>Transcript</button>
          )}
        </div>
      </div>
      {banner && view === "terminal" && <div className="skillbanner" role="status">{banner}</div>}
      {find && (
        <FindBar
          tabId={tab.id}
          hasSession={!!tab.sessionId}
          scope={scope}
          onScope={(sc) => { setScope(sc); setView(sc === "session" ? "transcript" : "terminal"); }}
          query={q}
          onQuery={setQ}
          onAll={(text) => onSearchAll(text)}
          onClose={() => { setFind(false); setScope("terminal"); setView("terminal"); entry(tab.id).term.focus(); }}
        />
      )}
      {!tab.alive && (
        <div className="exited" role="status">
          <span>{tab.tool ? (tab.exitCode === 0 ? "Finished." : "This stopped before it was done. The messages below say why.") : `Claude Code exited${tab.exitCode !== null ? ` (code ${tab.exitCode})` : ""}.`}</span>
          {tab.sessionId && <button className="btn" onClick={onResume}>Resume</button>}
          <button className="btn" onClick={onClose}>Close</button>
        </div>
      )}
      <div className="termrow">
        <div className="termbox" ref={box} style={{ display: view === "terminal" ? "block" : "none" }} />
        {view !== "terminal" || tab.tool ? null : usage
          ? <UsagePanel status={status} visible={visible} onClose={() => setUsage(false)} onCompact={tab.alive ? compact : undefined} />
          : (
            <button className="usagerail" aria-label="Show usage and clipboard" title="Show usage and clipboard" onClick={() => setUsage(true)}>
              <span aria-hidden="true">‹</span><span className="usagerail-t">Usage &amp; Clipboard</span>
            </button>
          )}
      </div>
      {view === "terminal" && !tab.tool && <QuickCommands tabId={tab.id} alive={tab.alive} onAll={() => setPalette(true)} onTyped={(c) => { if (c === "/usage") setUsage(true); }} />}
      {palette && (
        <CommandPalette tabId={tab.id} configDir={tab.configDir} onClose={() => { setPalette(false); entry(tab.id).term.focus(); }} />
      )}
      {view === "transcript" && tab.sessionId && (
        <div className="termtranscript"><TranscriptPane id={tab.sessionId} version={null} filter={find && scope === "session" ? q : undefined} /></div>
      )}
    </div>
  );
}
