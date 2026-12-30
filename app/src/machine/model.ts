// Set up this computer (see crates/ezzio-core/src/machine.rs).
import type { Tool } from "../term/tabs";

export type Found = { root: boolean; apt: boolean; basics: boolean; claude: string | null; node: string | null };
export type Machine = {
  windows: boolean; distro: string | null; found: Found | null; unsure: boolean; signed_in: boolean;
  commands: [Tool, string][]; wsl_command: string;
};

export type Step =
  | "nothing"   // not on Windows: Ezzio installs only into WSL
  | "unsure"    // WSL gave no answer, so nothing may be called missing
  | "wsl"       // no WSL, or no Linux in it
  | "user"      // Linux is there, but its user isn't made yet
  | "tools"     // something is missing
  | "signin"
  | "done";

export const TOOL_NAMES: Record<Tool, string> = { basics: "curl and git", claude: "Claude Code", node: "Node.js" };

export function missing(m: Machine): Tool[] {
  const f = m.found;
  if (!f) return [];
  return (["basics", "claude", "node"] as Tool[]).filter((t) => !f[t]);
}

// The one next thing to do. Someone who uses Claude Code on Windows itself
// and has no WSL is done: nothing is missing for them.
export function nextStep(m: Machine): Step {
  if (!m.windows) return "nothing";
  if (m.unsure) return "unsure";
  if (!m.distro) return m.signed_in ? "done" : "wsl";
  if (!m.found) return "unsure";
  // Only for a fresh Linux: some people do use root.
  if (m.found.root && !m.found.claude && !m.signed_in) return "user";
  if (missing(m).length > 0) return "tools";
  return m.signed_in ? "done" : "signin";
}

// curl and git come first, and Claude Code can't be fetched without them.
export function canInstall(m: Machine, picked: Set<Tool>): string | null {
  if (picked.size === 0) return "Tick something to install.";
  if (picked.has("basics") && !m.found?.apt) return "Ezzio can install curl and git only where apt-get is. Install them with your Linux's own tool, then check again.";
  if (missing(m).includes("basics") && !picked.has("basics")) return "Tick curl and git too: the others are fetched with them.";
  return null;
}
