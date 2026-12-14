import { useEffect, useState } from "react";
import { onIndexChanged, onUsageChanged } from "../api";

// Re-runs `load` now, when usage or the index changes, and every 30 s, but
// only while `enabled` (a hidden tab or popover doesn't poll). The value is
// cleared when the deps change, so another session's numbers never show.
export function useLive<T>(load: () => Promise<T>, deps: unknown[], enabled = true): T | null {
  const [value, setValue] = useState<T | null>(null);
  useEffect(() => setValue(null), deps);
  useEffect(() => {
    if (!enabled) return;
    let live = true;
    let busy = false;
    const run = () => {
      if (busy) return;
      busy = true;
      load().then((v) => live && setValue(v), () => {}).finally(() => { busy = false; });
    };
    run();
    const subs = [onUsageChanged(run), onIndexChanged(run)];
    const tick = setInterval(run, 30_000);
    return () => { live = false; clearInterval(tick); subs.forEach((p) => p.then((off) => off())); };
  }, [...deps, enabled]);
  return value;
}
