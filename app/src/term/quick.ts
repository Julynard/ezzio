// The quick-command bar: the last 6 slash commands used, topped up with defaults.
export const DEFAULT_QUICK = ["/usage", "/compact", "/context", "/model", "/clear", "/rewind"];

export function quickCommands(recent: string[], n = 6): string[] {
  const out: string[] = [];
  for (const c of [...recent, ...DEFAULT_QUICK]) {
    if (!out.includes(c)) out.push(c);
    if (out.length === n) break;
  }
  return out;
}
