import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { closeToast, currentToasts, onToasts, type Toast } from "./notify";

const SHOWN_MS = 5000;

// Bottom-left stack. A popover, so it stays above dialogs and menus.
export function Toasts() {
  const toasts = useSyncExternalStore(onToasts, currentToasts);
  const box = useRef<HTMLDivElement>(null);
  const any = toasts.length > 0;
  useEffect(() => {
    if (any) box.current?.showPopover();
    else box.current?.hidePopover();
  }, [any]);
  return (
    <div ref={box} popover="manual" className="toasts" role="region" aria-label="Notifications">
      {toasts.map((t) => <Card key={t.id} toast={t} />)}
    </div>
  );
}

// Leaves by itself after a few seconds, but not while pointed at or focused.
// Errors stay until closed.
function Card({ toast }: { toast: Toast }) {
  const [held, setHeld] = useState(false);
  useEffect(() => {
    (document as Document & { ariaNotify?: (text: string) => void }).ariaNotify?.(toast.text);
  }, [toast.id]);
  useEffect(() => {
    if (held || toast.tone === "error") return;
    const t = setTimeout(() => closeToast(toast.id), SHOWN_MS);
    return () => clearTimeout(t);
  }, [held, toast.id, toast.tone]);
  return (
    <div className={`toast toast-${toast.tone}`} onPointerEnter={() => setHeld(true)} onPointerLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)} onBlur={() => setHeld(false)}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" aria-hidden="true">
        {toast.tone === "ok" ? <path d="m5 12.5 4.5 4.5L19 7.5" /> : <path d="M12 6v8M12 17.5v.5" />}
      </svg>
      <span>{toast.text}</span>
      {toast.action && (
        <button type="button" className="linkish" onClick={() => { closeToast(toast.id); toast.action!.run(); }}>{toast.action.label}</button>
      )}
      <button type="button" className="x" aria-label="Close notification" onClick={() => closeToast(toast.id)}>×</button>
    </div>
  );
}
