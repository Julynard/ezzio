import { useEffect, useRef, useState } from "react";
import { themeNow } from "../theme/store";
import { entry } from "./host";

export type Scope = "terminal" | "session" | "all";

// Every match is orange: dark for the others, bright with a light edge for the
// current one. Deep enough for light text, or pale enough for dark text.
const decor = () => themeNow().theme.kind === "light" ? {
  matchBackground: "#FFE0B8",
  activeMatchBackground: "#FFB45C",
  activeMatchBorder: "#A94F0C",
  matchOverviewRuler: "#D98A3D",
  activeMatchColorOverviewRuler: "#A94F0C",
} : {
  matchBackground: "#7A3F10",
  activeMatchBackground: "#E0670C",
  activeMatchBorder: "#FFC27A",
  matchOverviewRuler: "#B0581A",
  activeMatchColorOverviewRuler: "#FF8A1F",
};

type Props = {
  tabId: number;
  hasSession: boolean;
  scope: Scope;
  onScope: (s: Scope) => void;
  query: string;
  onQuery: (q: string) => void;
  onAll: (q: string) => void;
  onClose: () => void;
};

export function FindBar({ tabId, hasSession, scope, onScope, query, onQuery, onAll, onClose }: Props) {
  const input = useRef<HTMLInputElement | null>(null);
  const [count, setCount] = useState<{ index: number; total: number } | null>(null);

  useEffect(() => {
    const e = entry(tabId);
    const sub = e.search.onDidChangeResults((r) => setCount({ index: r.resultIndex, total: r.resultCount }));
    input.current?.focus();
    return () => { sub.dispose(); e.search.clearDecorations(); };
  }, [tabId]);

  useEffect(() => {
    const e = entry(tabId);
    if (scope !== "terminal" || !query) { e.search.clearDecorations(); setCount(null); return; }
    e.search.findNext(query, { incremental: true, decorations: decor() });
  }, [query, scope, tabId]);

  const step = (back: boolean) => {
    if (scope !== "terminal" || !query) return;
    const e = entry(tabId);
    if (back) e.search.findPrevious(query, { decorations: decor() });
    else e.search.findNext(query, { decorations: decor() });
  };

  return (
    <div className="findbar" role="search">
      <input ref={input} className="field mono" aria-label="Find" placeholder="Find" value={query}
        onChange={(e) => onQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") onClose();
          if (e.key === "Enter") {
            if (scope === "all") onAll(query);
            else step(e.shiftKey);
          }
        }} />
      {scope === "terminal" && query && (
        <span className="meta">{count && count.total > 0 ? `${count.index + 1} of ${count.total}` : "No matches"}</span>
      )}
      {scope === "terminal" && (
        <>
          <button className="qc" aria-label="Previous match" onClick={() => step(true)}>↑</button>
          <button className="qc" aria-label="Next match" onClick={() => step(false)}>↓</button>
        </>
      )}
      <div className="subtabs" role="group" aria-label="Search scope">
        <button className={scope === "terminal" ? "tab on" : "tab"} onClick={() => onScope("terminal")}>Terminal</button>
        {hasSession && <button className={scope === "session" ? "tab on" : "tab"} onClick={() => onScope("session")}>Whole session</button>}
        <button className={scope === "all" ? "tab on" : "tab"} onClick={() => onScope("all")}>All sessions</button>
      </div>
      {scope === "all" && <button className="qc" onClick={() => onAll(query)}>Search</button>}
      <span className="meta mono">Ctrl Shift F</span>
      <button className="qc" aria-label="Close find" onClick={onClose}>×</button>
    </div>
  );
}
