import { useEffect, useState } from "react";
import { api, type DeletePreview } from "../api";

type Props = { ids: string[]; title: string | null; onClose: () => void; onDone: () => void };

// Confirms a delete and says exactly where the files go.
export function DeleteDialog({ ids, title, onClose, onDone }: Props) {
  const [preview, setPreview] = useState<DeletePreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  useEffect(() => {
    api.deletePreview(ids).then(setPreview, (e) => setMessage(String(e)));
  }, [ids.join(",")]);

  const where = () => {
    if (!preview) return "";
    const parts = [];
    if (preview.linux_distros.length)
      parts.push(`the Linux trash in ${preview.linux_distros.join(", ")} (~/.local/share/Trash). You can restore it from there`);
    if (preview.recycle_bin) parts.push("the Recycle Bin. You can restore it from the Recycle Bin");
    return parts.length ? `Moves the transcript to ${parts.join("; and ")}.` : "Removes it from Ezzio.";
  };

  const del = async () => {
    setBusy(true);
    try {
      const r = await api.deleteSessions(ids);
      if (r.failed.length || r.refused_running.length) {
        setMessage([
          r.failed.length ? `Couldn't delete ${r.failed.length}: ${r.failed.map(([, m]) => m).join("; ")}` : "",
          r.refused_running.length ? `${r.refused_running.length} running, not deleted.` : "",
        ].filter(Boolean).join(" "));
        setBusy(false);
        onDone();
        return;
      }
      onDone();
      onClose();
    } catch (e) {
      setMessage(String(e));
      setBusy(false);
    }
  };

  const hide = async () => {
    await api.setHidden(ids, true);
    onDone();
    onClose();
  };

  return (
    <div role="alertdialog" aria-label="Delete sessions" className="card confirm">
      <strong>{ids.length === 1 && title ? `Delete “${title}”?` : `Delete ${ids.length} sessions?`}</strong>
      <span className="meta">{preview ? `${where()} It also leaves Ezzio, with Ezzio's saved copy.` : "Checking…"}</span>
      {preview && preview.running.length > 0 && (
        <span className="error">Running, so it won't be deleted: {preview.running.join(", ")}</span>
      )}
      {message && <span className="error">{message}</span>}
      <div className="actions">
        <button className="btn" onClick={onClose}>Cancel</button>
        <button className="btn" onClick={hide}>Hide from Ezzio only</button>
        <button className="btn danger-btn" disabled={busy || !preview} onClick={del}>{busy ? "Deleting…" : "Delete"}</button>
      </div>
      <span className="meta">Running sessions can't be deleted.</span>
    </div>
  );
}
