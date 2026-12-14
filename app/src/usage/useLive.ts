import { useEffect, useState } from "react";
import { onIndexChanged, onUsageChanged } from "../api";

// Re-runs `load` now, when usage or the index changes, and every 30 s.
export function useLive<T>(load: () => Promise<T>, deps: unknown[]): T | null {
  const [value, setValue] = useState<T | null>(null);
  useEffect(() => {
    let live = true;
    const run = () => { load().then((v) => live && setValue(v), () => {}); };
    run();
    const subs = [onUsageChanged(run), onIndexChanged(run)];
    const tick = setInterval(run, 30_000);
    return () => { live = false; clearInterval(tick); subs.forEach((p) => p.then((off) => off())); };
  }, deps);
  return value;
}
