import { api } from "../api";

export function QuitDialog({ running, onCancel }: { running: number; onCancel: () => void }) {
  return (
    <div className="modal-back">
      <div className="card modal confirm" role="alertdialog" aria-label="Quit Ezzio">
        <h2>Quit Ezzio?</h2>
        <span className="meta">
          Claude Code or an installation is running in {running} {running === 1 ? "tab" : "tabs"}. Quitting stops {running === 1 ? "it" : "them"}.
          Closing the window instead keeps everything running.
        </span>
        <div className="actions">
          <button className="btn primary" autoFocus onClick={onCancel}>Keep running</button>
          <button className="btn danger-btn" onClick={() => api.quitApp()}>Quit anyway</button>
        </div>
      </div>
    </div>
  );
}
