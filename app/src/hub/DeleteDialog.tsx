import { useEffect, useState } from "react";
import { api, type DeletePreview } from "../api";
import { act, count, notify } from "../ui/notify";
import { deleteOutcome, deleteWhere } from "./model";

type Props = { ids: string[]; title: string | null; onClose: () => void; onDone: () => void };

// Confirms a delete and says exactly where the files go.
export function DeleteDialog({ ids, title, onClose, onDone }: Props) {
  const [preview, setPreview] = useState<DeletePreview | null>(null);
  const [withFiles, setWithFiles] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  useEffect(() => {
    api.deletePreview(ids).then(setPreview, (e) => setMessage(String(e)));
  }, [ids.join(",")]);

  // Something changed (some sessions went) even if the dialog stays open.
  const [changed, setChanged] = useState(false);
  const close = () => {
    if (changed) onDone();
    onClose();
  };

  const del = async () => {
    setBusy(true);
    try {
      const out = deleteOutcome(await api.deleteSessions(ids, withFiles));
      if (out.close) {
        onClose();
        onDone();
        notify(`Deleted ${count(ids.length, "session")}`);
        return;
      }
      setChanged(true);
      setMessage(out.message);
    } catch (e) {
      setMessage(String(e));
    }
    setBusy(false);
  };

  const hide = async () => {
    if (!(await act(() => api.setHidden(ids, true), `Hid ${count(ids.length, "session")}`))) return;
    onClose();
    onDone();
  };

  return (
    <div className="modal-back" onClick={close} onKeyDown={(e) => { if (e.key === "Escape") close(); }}>
    <div role="alertdialog" aria-modal="true" aria-label="Delete sessions" className="card modal confirm" onClick={(e) => e.stopPropagation()}>
      <strong>{ids.length === 1 && title ? `Delete “${title}”?` : `Delete ${count(ids.length, "session")}?`}</strong>
      <span className="meta">{preview ? `${deleteWhere(preview)} It also leaves Ezzio.` : "Checking…"}</span>
      {preview && preview.running.length > 0 && (
        <span className="error">Running, so it won't be deleted: {preview.running.join(", ")}</span>
      )}
      {preview && preview.files > 0 && (
        <label className="check"><input type="checkbox" checked={withFiles} onChange={(e) => setWithFiles(e.target.checked)} /> Also delete {ids.length === 1 ? "its" : "their"} {count(preview.files, "file")} and links saved in Ezzio</label>
      )}
      {message && <span className="error">{message}</span>}
      <div className="actions">
        <button className="btn" autoFocus onClick={close}>{changed ? "Close" : "Cancel"}</button>
        <button className="btn" onClick={hide}>Hide from Ezzio only</button>
        <button className="btn danger-btn" disabled={busy || !preview || changed} onClick={del}>{busy ? "Deleting…" : "Delete"}</button>
      </div>
      <span className="meta">Running sessions can't be deleted.</span>
    </div>
    </div>
  );
}
