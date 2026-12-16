// Keys Ezzio handles before the terminal, and small rules for tabs.
import type { Status } from "../hub/model";

type KeyLike = { type: string; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean; code: string };
export type KeyAction = "copy" | "paste" | "palette" | "find" | "wordBack" | "wordForward" | "pass";

// Uses key positions (`code`), so Russian, Greek or Hebrew layouts work too.
// Ctrl+C copies only when text is selected; otherwise it stays Claude's interrupt.
export function keyAction(e: KeyLike, hasSelection: boolean): KeyAction {
  if (e.type !== "keydown" || !e.ctrlKey || e.metaKey) return "pass";
  if (e.code === "KeyC" && (e.shiftKey || hasSelection)) return "copy";
  if (e.code === "KeyV" && !e.shiftKey) return "paste";
  if (e.code === "Slash" && !e.shiftKey) return "palette";
  if (e.code === "KeyF" && e.shiftKey) return "find";
  // Delete a whole word, as in most editors (the terminal would send one character).
  if (e.code === "Backspace" && !e.shiftKey) return "wordBack";
  if (e.code === "Delete" && !e.shiftKey) return "wordForward";
  return "pass";
}

// A finished turn in the tab you are looking at is read at once (spec §5.3),
// but not while Ezzio is in the background.
export function sessionsToMarkRead(unread: string[], visibleSession: string | null, focused: boolean): string[] {
  return focused && visibleSession && unread.includes(visibleSession) ? [visibleSession] : [];
}

// "Open in Ezzio terminal": not for a session running in another terminal
// (Ezzio can't take it over), nor for one that only exists as a copy.
export function canOpenInTerminal(status: Status, inEzzioTab: boolean, fromArchive: boolean): boolean {
  if (status === "gone" || fromArchive) return false;
  if (status === "running") return inEzzioTab;
  return true;
}
