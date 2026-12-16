import { useEffect, useState, type FormEvent } from "react";
import { api, onVaultChanged, type SecretRow, type VaultStatus } from "../api";
import { dateTime } from "../hub/model";
import { useTerm } from "../term/context";
import { act, count, notify } from "../ui/notify";
import { Dialog } from "./Dialogs";

// Where a secret was seen, in words.
const PLACE: Record<string, string> = {
  prompt: "Prompt", reply: "Claude's reply", paste: "Paste", doc: "Document", photo: "Text in a photo",
  title: "Session title", link: "Link", session: "Session copy",
};

export function useVault(): VaultStatus | null {
  const [s, setS] = useState<VaultStatus | null>(null);
  useEffect(() => {
    const load = () => api.vaultStatus().then(setS, () => {});
    load();
    const sub = onVaultChanged(load);
    // Notices when the section closes on its own after 5 minutes.
    const t = window.setInterval(load, 15_000);
    return () => { clearInterval(t); sub.then((off) => off()); };
  }, []);
  return s;
}

const LIMITS = "Protects Ezzio's own copies if someone takes them or opens Ezzio. It can't stop software running as you, and Claude Code's own files keep the originals: replace a key that was pasted.";

// Files › Protected: keys and passwords Ezzio found or was told to keep.
export function Protected({ status }: { status: VaultStatus | null }) {
  const [forgot, setForgot] = useState(false);
  if (!status) return <p className="empty">Loading…</p>;
  return (
    <div className="protected">
      {status.working && <p className="meta" role="status"><i className="spin" aria-hidden="true" /> Taking secrets out of Ezzio's copies…</p>}
      {status.unreadable && <p className="para danger">This protected section was made under another Windows account or PC, so it can't be opened here. Erase it to start again.</p>}
      {!status.has_pin ? <ChoosePin erased={status.erased} />
        : !status.open ? <Unlock status={status} onForgot={() => setForgot(true)} />
        : <Secrets />}
      <p className="meta para">{LIMITS}</p>
      {forgot && <ForgotDialog count={status.count} onClose={() => setForgot(false)} />}
    </div>
  );
}

function PinField({ label, value, onChange, autoFocus }: { label: string; value: string; onChange: (v: string) => void; autoFocus?: boolean }) {
  return (
    <label className="pinfield">
      <span className="cap">{label}</span>
      <input className="field mono" type="password" inputMode="numeric" autoComplete="off" maxLength={32} autoFocus={autoFocus}
        value={value} onChange={(e) => onChange(e.target.value.replace(/\D/g, ""))} />
    </label>
  );
}

function ChoosePin({ erased }: { erased: number }) {
  const [pin, setPin] = useState("");
  const [again, setAgain] = useState("");
  const [busy, setBusy] = useState(false);
  const ok = pin.length >= 6 && pin === again;
  const go = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    await act(() => api.setPin(pin), "PIN set. Ezzio is taking secrets out of its copies.");
    setBusy(false);
  };
  return (
    <form className="card pincard" onSubmit={go}>
      <h2>{erased ? "Choose a new PIN" : "Protect keys and passwords"}</h2>
      <p className="para">
        {erased
          ? `${count(erased, "protected item")} couldn't be found again after the PIN was erased. Anything Claude Code's own files still have comes back once you choose a new PIN.`
          : "Ezzio finds keys and passwords in your prompts, pastes, documents and photos, encrypts them, and takes them out of search. You need the PIN to see them."}
      </p>
      <p className="para"><strong>If you forget the PIN, the protected items are erased.</strong> Nobody can open them without it.</p>
      <div className="row-line wrap">
        <PinField label="PIN (6 or more digits)" value={pin} onChange={setPin} autoFocus />
        <PinField label="Same PIN again" value={again} onChange={setAgain} />
      </div>
      {again.length >= pin.length && again && pin !== again && <span className="meta danger">The two PINs aren't the same.</span>}
      <div className="actions"><button className="btn primary" disabled={!ok || busy}>{busy ? "Setting…" : "Set PIN"}</button></div>
    </form>
  );
}

function Unlock({ status, onForgot }: { status: VaultStatus; onForgot: () => void }) {
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);
  const go = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    try { await api.unlockVault(pin); } catch (err) { notify(String(err), "error"); setPin(""); }
    setBusy(false);
  };
  return (
    <form className="card pincard" onSubmit={go}>
      <h2>{count(status.count, "protected item")}</h2>
      <p className="para">Enter your PIN to see them. The section closes again 5 minutes after you last use it.</p>
      <div className="row-line wrap">
        <PinField label="PIN" value={pin} onChange={setPin} autoFocus />
      </div>
      <div className="actions">
        <button className="btn primary" disabled={pin.length < 6 || busy || status.wait > 0}>{busy ? "Opening…" : status.wait > 0 ? `Wait ${status.wait} s` : "Open"}</button>
        <button type="button" className="linkish" onClick={onForgot}>Forgot PIN?</button>
      </div>
    </form>
  );
}

function Secrets() {
  const term = useTerm();
  const [rows, setRows] = useState<SecretRow[] | null>(null);
  const [shown, setShown] = useState<Record<string, string>>({});
  const [changing, setChanging] = useState(false);
  useEffect(() => {
    const load = () => api.listSecrets().then(setRows, () => {});
    load();
    const sub = onVaultChanged(load);
    return () => { sub.then((off) => off()); };
  }, []);
  // A value on screen goes when the section closes.
  useEffect(() => () => setShown({}), []);
  const reveal = (id: string) => api.revealSecret(id).then((v) => setShown((s) => ({ ...s, [id]: v })), (e) => notify(String(e), "error"));
  // Copied with marks that keep it out of Ezzio's clipboard list and Win+V history.
  const copy = (id: string) => act(() => api.copySecret(id), "Copied");
  return (
    <>
      <div className="row-line">
        <span className="meta">{rows ? count(rows.length, "item") : "Loading…"}</span>
        <span className="chips">
          <button className="btn slim" onClick={() => setChanging(true)}>Change PIN</button>
          <button className="btn slim" onClick={() => api.lockVault()}>Lock</button>
        </span>
      </div>
      {rows?.length === 0 && <p className="empty">Nothing is protected yet. Ezzio adds keys and passwords as it finds them.</p>}
      {rows?.map((s) => (
        <div key={s.id} className="linkrow secretrow">
          <span className="linktext">
            <span className="clip">{s.kind}{s.name && <span className="meta"> · {s.name}</span>}</span>
            <span className="mono clip secretvalue">{shown[s.id] ?? `${s.hint}••••••••`}</span>
          </span>
          <span className="meta linkfrom">
            {s.places.slice(0, 2).map((p, i) => (
              <span key={`${p.session_id}${p.place}`}>{i ? "; " : ""}{PLACE[p.place] ?? p.place} · {p.at && `${dateTime(p.at).split(",")[0]} · `}
                <button className="linkish" onClick={() => term.showSession(p.session_id)}>session</button></span>
            ))}
            {s.places.length > 2 && ` and ${s.places.length - 2} more`}
          </span>
          <span className="chips nowrap">
            {shown[s.id] === undefined
              ? <button className="btn slim" onClick={() => reveal(s.id)}>Show</button>
              : <button className="btn slim" onClick={() => setShown(({ [s.id]: _, ...rest }) => rest)}>Hide</button>}
            <button className="btn slim" onClick={() => copy(s.id)}>Copy</button>
            <button className="btn slim" onClick={() => act(() => api.notASecret(s.id), "Put back: not a secret")}>Not a secret</button>
          </span>
        </div>
      ))}
      {changing && <ChangePinDialog onClose={() => setChanging(false)} />}
    </>
  );
}

function ChangePinDialog({ onClose }: { onClose: () => void }) {
  const [old, setOld] = useState("");
  const [pin, setPin] = useState("");
  const [again, setAgain] = useState("");
  const go = async (e: FormEvent) => { e.preventDefault(); if (await act(() => api.changePin(old, pin), "PIN changed")) onClose(); };
  return (
    <Dialog label="Change PIN" onClose={onClose}>
      <form className="pincard" onSubmit={go}>
        <h2>Change PIN</h2>
        <PinField label="Current PIN" value={old} onChange={setOld} autoFocus />
        <div className="row-line wrap">
          <PinField label="New PIN" value={pin} onChange={setPin} />
          <PinField label="New PIN again" value={again} onChange={setAgain} />
        </div>
        <div className="actions">
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" disabled={old.length < 6 || pin.length < 6 || pin !== again}>Change</button>
        </div>
      </form>
    </Dialog>
  );
}

function ForgotDialog({ count: n, onClose }: { count: number; onClose: () => void }) {
  const [typed, setTyped] = useState("");
  const go = async () => { if (await act(() => api.eraseProtected(), "Protected items erased. Choose a new PIN.")) onClose(); };
  return (
    <Dialog label="Forgot PIN" onClose={onClose}>
      <h2>Erase {count(n, "protected item")}?</h2>
      <p className="para">Without the PIN nobody can open them, Ezzio included. Erasing deletes them for good, then you choose a new PIN.</p>
      <p className="para">Ezzio keeps watching for the same keys. Any that Claude Code's own files still have come back under the new PIN; the rest are lost.</p>
      <label className="pinfield"><span className="cap">Type ERASE to confirm</span><input className="field" autoFocus value={typed} onChange={(e) => setTyped(e.target.value)} /></label>
      <div className="actions">
        <button className="btn" onClick={onClose}>Cancel</button>
        <button className="btn danger-btn" disabled={typed.trim().toUpperCase() !== "ERASE"} onClick={go}>Erase</button>
      </div>
    </Dialog>
  );
}
