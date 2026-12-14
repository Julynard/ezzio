import { useEffect, useState } from "react";
import { api, type DeletePreview } from "../api";
import { deleteOutcome, deleteWhere } from "./model";

type Props = { ids: string[]; title: string | null; onClose: () => void; onDone: () => void };

// Confirms a delete and says exactly where the files go.
export function DeleteDialog({ ids, title, onClose, onDone }: Props) {
  const [preview, setPreview] = useState<DeletePreview | null>(null);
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
      const out = deleteOutcome(await api.deleteSessions(ids));
      if (out.close) {
        onDone();
        onClose();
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
    await api.setHidden(ids, true);
    onDone();
    onClose();
  };

  return (
    <div role="alertdialog" aria-label="Delete sessions" className="card confirm">
      <strong>{ids.length === 1 && title ? `Delete “${title}”?` : `Delete ${ids.length} sessions?`}</strong>
      <span className="meta">{preview ? `${deleteWhere(preview)} It also leaves Ezzio.` : "Checking…"}</span>
      {preview && preview.running.length > 0 && (
        <span className="error">Running, so it won't be deleted: {preview.running.join(", ")}</span>
      )}
      {message && <span className="error">{message}</span>}
      <div className="actions">
        <button className="btn" onClick={close}>{changed ? "Close" : "Cancel"}</button>
        <button className="btn" onClick={hide}>Hide from Ezzio only</button>
        <button className="btn danger-btn" disabled={busy || !preview || changed} onClick={del}>{busy ? "Deleting…" : "Delete"}</button>
      </div>
      <span className="meta">Running sessions can't be deleted.</span>
    </div>
  );
}
