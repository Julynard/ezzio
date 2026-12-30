// Asked before closing a tab where Claude Code is still running, so a stray
// click on ✕ doesn't stop a session.
export function CloseTabDialog({ title, tool, onKeep, onClose }: { title: string; tool?: boolean; onKeep: () => void; onClose: () => void }) {
  return (
    <div className="modal-back" onKeyDown={(e) => { if (e.key === "Escape") onKeep(); }}>
      <div className="card modal confirm" role="alertdialog" aria-label="Close this tab?">
        <h2>Close this tab?</h2>
        <span className="meta">
          {tool
            ? <>“{title}” is still running. Closing the tab stops it part-way.</>
            : <>Claude Code is still running in “{title}”. Closing the tab stops it. You can resume the session later from the list.</>}
        </span>
        <div className="actions">
          <button className="btn primary" autoFocus onClick={onKeep}>Keep open</button>
          <button className="btn danger-btn" onClick={onClose}>Close tab</button>
        </div>
      </div>
    </div>
  );
}
