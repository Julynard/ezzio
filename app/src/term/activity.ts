// Whether a tab's Claude Code is working: while it works it redraws its
// spinner many times a second; at the prompt it sends nothing. Output that
// only answers the person (typed keys echoed back) or a resize (a full
// redraw) doesn't count. Kept pure so it can be tested.

export type Activity = { out: number; quietUntil: number };

/** A tab counts as working this long after its last counted output. */
export const BUSY_MS = 1500;
/** Output this soon after a key press is the key's echo. */
export const ECHO_MS = 300;
/** Output this soon after a resize is the redraw. */
export const REDRAW_MS = 800;

export const fresh = (): Activity => ({ out: 0, quietUntil: 0 });

/** Records output; false when it was echo or a redraw. */
export function noteOutput(a: Activity, now: number): boolean {
  if (now < a.quietUntil) return false;
  a.out = now;
  return true;
}

/** Ignore output for the next `ms` (after a key press or a resize). */
export function quiet(a: Activity, now: number, ms: number) {
  a.quietUntil = Math.max(a.quietUntil, now + ms);
}

export const isBusy = (a: Activity, now: number) => a.out > 0 && now - a.out < BUSY_MS;
