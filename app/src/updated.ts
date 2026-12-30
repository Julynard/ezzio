// Says once, after an update, which version runs now.
const KEY = "ezzio.seenVersion";

// Someone who is only now setting Ezzio up has nothing to compare with. For
// everyone else, no remembered version means an Ezzio from before this banner.
export function wasUpdated(seen: string | null, version: string, newHere: boolean): boolean {
  return seen === null ? !newHere : seen !== version;
}

export const seenVersion = () => localStorage.getItem(KEY);
export const markSeen = (version: string) => localStorage.setItem(KEY, version);
export const releaseNotes = (version: string) => `https://github.com/Julynard/ezzio/releases/tag/v${version}`;
