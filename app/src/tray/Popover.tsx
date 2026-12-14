import { emitTo } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { api, onUnreadChanged, relativeTime, type NumberedUnread, type SessionRow } from "../api";
import { Bell } from "../shell/Header";
import { AccountChip } from "../hub/Badges";
import { AccountsProvider } from "../accounts/context";
import { AccountSwitch } from "../accounts/AccountSwitch";
import { Bar } from "../usage/Bar";
import { useLive } from "../usage/useLive";
import { popoverSections } from "./sections";
import "../fonts";
import "../styles.css";

// The tray popover (mockup Tray.dc.html): finished sessions, running and
// pinned ones, 5-hour bars per account, Open Ezzio, Mark all read.
export function Popover() {
  return <AccountsProvider><PopoverBody /></AccountsProvider>;
}

function PopoverBody() {
  const [unread, setUnread] = useState<NumberedUnread[]>([]);
  // Only poll while the popover is showing.
  const [shown, setShown] = useState(document.visibilityState === "visible");
  useEffect(() => {
    const on = () => setShown(document.visibilityState === "visible");
    document.addEventListener("visibilitychange", on);
    return () => document.removeEventListener("visibilitychange", on);
  }, []);
  const rows = useLive(() => api.listSessions(), [], shown) ?? ([] as SessionRow[]);
  const accounts = useLive(() => api.accountUsage(), [], shown) ?? [];
  useEffect(() => {
    api.listUnread().then(setUnread);
    const sub = onUnreadChanged(setUnread);
    return () => { sub.then((off) => off()); };
  }, []);
  const { finished, active } = popoverSections(unread, rows);

  const open = async (id: string | null) => {
    if (id) await emitTo("main", "open-session", id);
    await api.showMainWindow();
  };

  return (
    <div className="popover">
      <div className="row-line pop-head">
        <span className="brand"><Bell size={18} /> Ezzio</span>
        <span className="meta">{unread.length ? `${unread.length} done · unread` : "All caught up"}</span>
      </div>
      <div className="pop-section">
        <div className="cap">New sessions use</div>
        <AccountSwitch />
      </div>
      {accounts.length > 0 && (
        <div className="pop-section">
          {accounts.map((a) => (
            <div key={a.org} className="row-line">
              <AccountChip org={a.org} />
              <div style={{ flex: 1 }}><Bar label="5-hour window" pct={a.five_hour?.pct ?? null} /></div>
            </div>
          ))}
        </div>
      )}
      <div className="pop-section">
        <div className="cap">Finished</div>
        {finished.length === 0 && <span className="meta">All caught up.</span>}
        {finished.map((f) => (
          <div key={f.id} className="row-line pop-item">
            <button className="pop-open" onClick={() => open(f.id)}>
              <span className="num">{f.n}</span>
              <span className="row-main"><span className="row-title">{f.title} is done</span><span className="meta">{f.project} · {relativeTime(f.at)}</span></span>
            </button>
            <button className="qc" aria-label={`Mark ${f.title} read`} onClick={() => api.markRead(f.id)}>✓</button>
          </div>
        ))}
      </div>
      {active.length > 0 && (
        <div className="pop-section">
          <div className="cap">Running · pinned</div>
          {active.map((r) => (
            <button key={r.id} className="pop-open" onClick={() => open(r.id)}>
              <span className={r.running ? "dot running" : "dot"} />
              <span className="row-main"><span className="row-title">{r.title}</span><span className="meta">{r.project} · {r.running ? "running" : "pinned"}</span></span>
            </button>
          ))}
        </div>
      )}
      <div className="actions pop-foot">
        <button className="btn primary" onClick={() => open(null)}>Open Ezzio</button>
        <button className="btn" disabled={!unread.length} onClick={() => api.markAllRead()}>Mark all read</button>
      </div>
    </div>
  );
}
