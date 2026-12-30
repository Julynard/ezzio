// Terminal tab list logic, kept pure so it can be tested.

export type Tab = { id: number; sessionId: string | null; title: string; alive: boolean; exitCode: number | null; skip?: boolean; configDir?: string; popped?: boolean; tool?: boolean };

export type TabTarget =
  | { kind: "Resume"; session_id: string }
  | { kind: "New"; config_dir: string; cwd: string | null; prompt?: string }
  // Installs something or signs in, in a tab of its own (machine_cmds.rs).
  | { kind: "Setup"; job: SetupJob };

export type SetupJob = { kind: "install"; tools: Tool[] } | { kind: "signin" } | { kind: "plugins" };
export type Tool = "basics" | "claude" | "node";

// Resuming a session that already runs in a tab focuses that tab instead of
// starting a second Claude Code on the same transcript.
export function openOrFocus(tabs: Tab[], active: number | null, target: TabTarget): { tabs: Tab[]; active: number | null; toOpen: boolean } {
  if (target.kind === "Resume") {
    const open = tabs.find((t) => t.alive && t.sessionId === target.session_id);
    if (open) return { tabs, active: open.id, toOpen: false };
  }
  return { tabs, active, toOpen: true };
}

// After closing: the right neighbour becomes active, else the left one, else the hub (null).
export function closeTab(tabs: Tab[], active: number | null, id: number): { tabs: Tab[]; active: number | null } {
  const i = tabs.findIndex((t) => t.id === id);
  const rest = tabs.filter((t) => t.id !== id);
  if (active !== id) return { tabs: rest, active };
  const next = rest[i] ?? rest[i - 1] ?? null;
  return { tabs: rest, active: next ? next.id : null };
}

export function markExited(tabs: Tab[], id: number, code: number | null): Tab[] {
  return tabs.map((t) => (t.id === id ? { ...t, alive: false, exitCode: code } : t));
}

// Claude Code names its terminal after the conversation ("✳ Fix the login
// page"); the mark before it is its spinner. Its bare name or a blank title
// says nothing, so the tab keeps the name Ezzio gave it.
export function termTitle(raw: string): string {
  const t = raw.replace(/^[^\p{L}\p{N}]+/u, "").trim();
  return /^claude( code)?$/i.test(t) ? "" : t;
}
