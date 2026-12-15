import { useEffect, useState, type ReactNode } from "react";
import { api } from "../api";
import { Dropdown } from "../ui/Dropdown";
import { act, count } from "../ui/notify";
import { sizeText } from "./model";

export function Dialog({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) {
  return (
    <div className="modal-back" onClick={onClose} onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div className="card modal" role="dialog" aria-modal="true" aria-label={label} onClick={(e) => e.stopPropagation()}>{children}</div>
    </div>
  );
}

// Lists files under another session too.
export function AttachDialog({ ids, sessions, onClose, onDone }: { ids: number[]; sessions: { id: string; title: string; project: string }[]; onClose: () => void; onDone: () => void }) {
  const [to, setTo] = useState("");
  const attach = async () => {
    const title = sessions.find((s) => s.id === to)?.title ?? "the session";
    if (await act(() => api.attachToSession(ids, to), `Attached ${count(ids.length, "file")} to ${title}`)) { onClose(); onDone(); }
  };
  return (
    <Dialog label="Attach to a session" onClose={onClose}>
      <h2>Attach {count(ids.length, "file")} to a session</h2>
      <span className="meta">{ids.length === 1 ? "It's" : "They're"} listed under both sessions. Claude doesn't see this; it's only for finding files here.</span>
      <Dropdown field label="Session" value={to} onChange={setTo} options={sessions.map((s) => ({ value: s.id, label: s.title, hint: s.project }))} />
      <div className="actions">
        <button className="btn" onClick={onClose}>Cancel</button>
        <button className="btn primary" disabled={!to} onClick={attach}>Attach</button>
      </div>
    </Dialog>
  );
}

export function DeleteFilesDialog({ ids, listed, onClose, onDone }: { ids: number[]; listed: number; onClose: () => void; onDone: () => void }) {
  const saved = ids.length - listed;
  const del = async () => { if (await act(() => api.deleteFiles(ids), `Deleted ${count(ids.length, "file")} from Ezzio`)) { onClose(); onDone(); } };
  return (
    <Dialog label="Delete files" onClose={onClose}>
      <h2>Delete {count(ids.length, "file")} from Ezzio?</h2>
      {saved > 0 && <p className="para">{saved === 1 ? "Ezzio's saved copy is" : `Ezzio's ${saved} saved copies are`} deleted for good. The original on your PC, if there is one, isn't touched.</p>}
      {listed > 0 && <p className="para">{count(listed, "file")} Claude edited {listed === 1 ? "leaves" : "leave"} this list only. Your project isn't touched.</p>}
      <div className="actions">
        <button className="btn" autoFocus onClick={onClose}>Cancel</button>
        <button className="btn danger-btn" onClick={del}>Delete</button>
      </div>
    </Dialog>
  );
}

const AGES = [["30", "30 days"], ["90", "3 months"], ["180", "6 months"], ["365", "1 year"]].map(([value, label]) => ({ value, label }));

export function CleanUpDialog({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
  const [days, setDays] = useState("90");
  const [found, setFound] = useState<{ count: number; bytes: number } | null>(null);
  useEffect(() => {
    let live = true;
    setFound(null);
    api.cleanUpPreview(Number(days)).then((f) => live && setFound(f), () => {});
    return () => { live = false; };
  }, [days]);
  const go = async () => { if (await act(() => api.cleanUp(Number(days)), `Deleted ${count(found!.count, "file")}, ${sizeText(found!.bytes)} freed`)) { onClose(); onDone(); } };
  return (
    <Dialog label="Clean up old files" onClose={onClose}>
      <h2>Clean up old files</h2>
      <div className="row-line"><span>Delete saved copies older than</span><Dropdown field label="Age" value={days} onChange={setDays} options={AGES} /></div>
      <p className="para">
        {!found ? "Counting…" : found.count === 0 ? "Nothing is that old." : `${count(found.count, "file")}, ${sizeText(found.bytes)}. They're deleted for good; sessions and your project files stay.`}
      </p>
      <div className="actions">
        <button className="btn" onClick={onClose}>Cancel</button>
        <button className="btn danger-btn" disabled={!found?.count} onClick={go}>Delete them</button>
      </div>
    </Dialog>
  );
}
