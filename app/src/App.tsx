import { useState } from "react";
import { Connect } from "./screens/Connect";
import { Sessions } from "./screens/Sessions";
import "./styles.css";

type Tab = "sessions" | "connect";

function Bell() {
  return (
    <svg width="22" height="22" viewBox="0 0 256 256" aria-hidden="true">
      <path d="M38 182a90 90 0 0 1 180 0z" fill="#E6E8EC" />
      <rect x="116" y="74" width="24" height="26" fill="#E6E8EC" />
      <circle cx="128" cy="58" r="28" fill="#E8964A" />
      <rect x="18" y="194" width="220" height="30" rx="15" fill="#E6E8EC" />
    </svg>
  );
}

export default function App() {
  const [tab, setTab] = useState<Tab>("sessions");
  return (
    <div className="app">
      <header className="header">
        <span className="brand"><Bell /> Ezzio</span>
        <nav className="tabs" aria-label="Sections">
          <button className={tab === "sessions" ? "tab on" : "tab"} onClick={() => setTab("sessions")}>Sessions</button>
          <button className={tab === "connect" ? "tab on" : "tab"} onClick={() => setTab("connect")}>Connect</button>
        </nav>
      </header>
      <main>{tab === "sessions" ? <Sessions /> : <Connect />}</main>
    </div>
  );
}
