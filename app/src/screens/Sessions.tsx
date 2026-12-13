import { useEffect, useState } from "react";
import { api, onDirsReady, onUnreadChanged, relativeTime, type NumberedUnread, type SessionRow } from "../api";

export function Sessions() {
  const [rows, setRows] = useState<SessionRow[]>([]);
  const [unread, setUnread] = useState<NumberedUnread[]>([]);
  const [loading, setLoading] = useState(true);

  const refresh = async () => {
    const [r, u] = await Promise.all([api.listSessions(), api.listUnread()]);
    setRows(r);
    setUnread(u);
    setLoading(false);
  };

  useEffect(() => {
    refresh();
    const subs = [onUnreadChanged((all) => { setUnread(all); refresh(); }), onDirsReady(refresh)];
    return () => { subs.forEach((p) => p.then((off) => off())); };
  }, []);

  return (
    <div className="screen">
      {unread.length > 0 && (
        <section className="card">
          <div className="row between">
            <h2>Done · {unread.length} unread</h2>
            <button className="btn" onClick={() => api.markAllRead()}>Mark all read</button>
          </div>
          <ul className="list">
            {unread.map((u) => (
              <li key={u.entry.session_id} className="item">
                <span className="num">{u.n}</span>
                <span className="grow">
                  <span className="title">{u.entry.title} is done</span>
                  <span className="meta">{u.entry.project} · {relativeTime(u.entry.stopped_at)}</span>
                </span>
                <button className="btn" aria-label={`Mark ${u.entry.title} read`} onClick={() => api.markRead(u.entry.session_id)}>Mark read</button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <h1>Recent sessions</h1>
      {loading && <p className="meta">Looking for Claude Code sessions…</p>}
      {!loading && rows.length === 0 && (
        <p className="meta">No sessions found yet. Ezzio looks in each WSL distro's ~/.claude folder.</p>
      )}
      <ul className="list">
        {rows.map((s) => (
          <li key={s.id} className="item">
            <span className={s.unread_n ? "dot unread" : "dot"} aria-hidden="true" />
            <span className="grow">
              <span className={s.unread_n ? "title strong" : "title"}>{s.title}</span>
              <span className="meta">{s.project} · {relativeTime(s.last_activity)}</span>
            </span>
            {s.org_ids.map((o) => (
              <span key={o} className="badge" title={`Account ${o}`}>{o.slice(0, 4)}</span>
            ))}
            {s.unread_n && <span className="num">{s.unread_n}</span>}
          </li>
        ))}
      </ul>
    </div>
  );
}
