import { useEffect, useState } from "react";
import { api, type PiecesPlan, type Project } from "../api";
import { Dialog } from "../files/Dialogs";
import { notify } from "../ui/notify";

// "Add missing pieces (preview first)": Ezzio writes the simple pieces, a
// Claude session writes the ones that must describe the real project.
export function PiecesDialog({ p, onClose, onSession }: { p: Project; onClose: () => void; onSession: (prompt: string) => void }) {
  const [plan, setPlan] = useState<PiecesPlan | null>(null);
  const [error, setError] = useState("");
  const [session, setSession] = useState(true);
  const [busy, setBusy] = useState(false);
  useEffect(() => { api.piecesPreview(p.place, p.path).then(setPlan, (e) => setError(String(e))); }, [p.place, p.path]);
  const writes = plan ? [
    plan.claude_md && "CLAUDE.md with the line @AGENTS.md",
    plan.ignore_lines.length > 0 && `.gitignore: adds ${plan.ignore_lines.join(", ")}`,
    plan.check && "scripts/check that runs the project's tests",
  ].filter(Boolean) as string[] : [];
  const claude = plan?.prompt ? [!p.ai[0] && "AGENTS.md", !p.ai[1] && !plan.claude_md && "@AGENTS.md at the top of CLAUDE.md", !p.ai[2] && "the verify skill and its feature map"].filter(Boolean) as string[] : [];
  const apply = async () => {
    setBusy(true);
    let ok = true;
    if (writes.length) {
      try {
        const wrote = await api.addPieces(p.place, p.path);
        notify(wrote.length ? `Wrote ${wrote.join(", ")} in ${p.name}` : `Nothing needed writing in ${p.name}`);
      } catch (e) {
        ok = false;
        setError(String(e));
      }
    }
    setBusy(false);
    if (!ok) return;
    if (session && plan?.prompt) onSession(plan.prompt);
    onClose();
  };
  return (
    <Dialog label="Add missing pieces" onClose={onClose}>
      <h2>Add missing pieces to {p.name}</h2>
      {error && <p className="notice" role="alert">{error}</p>}
      {!plan && !error && <span className="meta">Looking inside the folder…</span>}
      {plan && (
        <>
          {writes.length > 0 && <><span className="cap">Ezzio writes now</span><ul className="plainlist">{writes.map((w) => <li key={w}>{w}</li>)}</ul></>}
          {claude.length > 0 && (
            <>
              <span className="cap">A Claude session writes, from the code</span>
              <ul className="plainlist">{claude.map((w) => <li key={w}>{w}</li>)}</ul>
              <label className="row-line soft"><input type="checkbox" checked={session} onChange={(e) => setSession(e.target.checked)} /> Start that session now</label>
            </>
          )}
          {writes.length === 0 && claude.length === 0 && <span className="meta">Nothing is missing.</span>}
          <span className="meta small">Existing files are never replaced; .gitignore only gets lines added.</span>
        </>
      )}
      <div className="actions">
        <button className="btn" onClick={onClose}>Cancel</button>
        <button className="btn primary" disabled={!plan || busy || (writes.length === 0 && !(session && claude.length))} onClick={apply}>
          {writes.length && session && claude.length ? "Add and start session" : claude.length && session ? "Start session" : "Add"}
        </button>
      </div>
    </Dialog>
  );
}
