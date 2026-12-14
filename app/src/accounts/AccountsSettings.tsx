import { useState } from "react";
import { api } from "../api";
import { ACCOUNT_COLORS, badgeColors, type Account } from "./model";
import { useAccounts } from "./context";

function Row({ a, onSaved }: { a: Account; onSaved: () => void }) {
  const [name, setName] = useState(a.name);
  const [error, setError] = useState("");
  const save = (n: string, color: string) => api.setAccount(a.org, n, color).then(onSaved, (e) => setError(String(e)));
  const c = badgeColors(a.color);
  return (
    <div className="card">
      <div className="row-line">
        <span className="badge" style={{ color: c.fg, background: c.bg, borderColor: c.border }}>{a.letter}</span>
        <input className="field grow-field" aria-label="Account name" value={name} onChange={(e) => setName(e.target.value)}
          onBlur={() => { if (name.trim() && name !== a.name) save(name, a.color); }}
          onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />
      </div>
      <div className="swatches">
        {ACCOUNT_COLORS.map((col) => (
          <button key={col} aria-label={`Colour ${col}`} className={col === a.color ? "swatch-btn on" : "swatch-btn"} style={{ background: col }} onClick={() => save(a.name, col)} />
        ))}
      </div>
      <span className="meta mono">{a.login_dir ?? "Not signed in on this PC (seen in older sessions)"}</span>
      {a.extra_dirs.map((d) => <span key={d} className="meta mono">also signed in: {d}</span>)}
      {error && <span className="error">{error}</span>}
    </div>
  );
}

export function AccountsSettings() {
  const { accounts, refresh } = useAccounts();
  return (
    <section className="screen-section">
      <h2>Accounts</h2>
      <span className="meta">Names and colours are yours to set; badges use the name's first letter.</span>
      {accounts.map((a) => <Row key={a.org} a={a} onSaved={refresh} />)}
    </section>
  );
}
