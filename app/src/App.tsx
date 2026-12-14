import { useEffect, useRef, useState } from "react";
import "./fonts";
import { Hub } from "./hub/Hub";
import { Connect } from "./screens/Connect";
import { Header } from "./shell/Header";
import "./styles.css";

export default function App() {
  const [view, setView] = useState<"sessions" | "settings">("sessions");
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="app">
      <Header view={view} onView={setView} query={query} onQuery={setQuery} searchRef={searchRef} />
      {view === "sessions" ? <Hub query={query} /> : <Connect />}
    </div>
  );
}
