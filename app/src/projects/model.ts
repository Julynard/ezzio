import type { HostKind, Project } from "../api";

export type HostFilter = "all" | "github" | "gitlab" | "bitbucket" | "other" | "none";

export const HOSTS: [HostFilter, string][] = [
  ["all", "All projects"], ["github", "GitHub"], ["gitlab", "GitLab"], ["bitbucket", "Bitbucket"], ["other", "Other hosts"], ["none", "Not connected"],
];

export const HEADINGS: Record<HostFilter, string> = {
  all: "Projects", github: "GitHub projects", gitlab: "GitLab projects", bitbucket: "Bitbucket projects", other: "Other hosts", none: "Not connected",
};

export const HOST_LABEL: Record<HostKind, string> = {
  github: "GitHub", gitlab: "GitLab", bitbucket: "Bitbucket", bitbucketserver: "Bitbucket Server", other: "Other host",
};

export const AI_CHECKS = [
  "AGENTS.md",
  "CLAUDE.md that imports AGENTS.md",
  "verify skill with feature map",
  "scripts/check (one command)",
  ".gitignore covers .env, .audit/, local settings",
];

export function hostOf(p: Project): HostFilter {
  const k = p.remote?.kind;
  if (!k) return "none";
  return k === "bitbucketserver" ? "bitbucket" : k;
}

export function statusText(p: Project): string {
  if (!p.probed) return "Reading git…";
  if (!p.exists) return "Folder not found";
  if (!p.git) return "Not a git repository";
  if (!p.remote && !p.url) return `Git, but no remote · ${p.commits == null ? "no commits yet" : `${p.commits} commit${p.commits === 1 ? "" : "s"}`}`;
  const parts = [p.changed ? `${p.changed} changed` : "Clean"];
  if (!p.upstream) parts.push("no upstream");
  else if (!p.ahead && !p.behind) parts.push("up to date");
  else {
    if (p.ahead) parts.push(`ahead ${p.ahead}`);
    if (p.behind) parts.push(`behind ${p.behind}`);
  }
  return parts.join(" · ");
}

export function aiText(p: Project): string {
  const n = p.ai.filter(Boolean).length;
  return `${n} of 5${n === 5 ? " ✓" : ""}`;
}

export function hostCounts(list: Project[]): Record<HostFilter, number> {
  const c: Record<HostFilter, number> = { all: list.length, github: 0, gitlab: 0, bitbucket: 0, other: 0, none: 0 };
  for (const p of list) c[hostOf(p)]++;
  return c;
}

export function filterProjects(list: Project[], host: HostFilter, query: string): Project[] {
  const q = query.trim().toLowerCase();
  return list.filter((p) => (host === "all" || hostOf(p) === host)
    && (!q || [p.name, p.path, p.url ?? "", p.branch ?? "", ...p.folders].some((t) => t.toLowerCase().includes(q))));
}

/** `/home/<user>/x` and `/root/x` as `~/x`. */
export function shortPath(path: string): string {
  const m = path.match(/^\/home\/[^/]+(\/.*)?$/) ?? path.match(/^\/root(\/.*)?$/);
  return m ? `~${m[1] ?? ""}` : path;
}

/** The repo owner, and the account when it differs. */
export function accountText(p: Project): string {
  if (!p.remote) return p.git ? "Local git only" : "No git yet";
  const owner = p.remote.path.split("/")[0];
  return owner === p.remote.account_name ? owner : `${owner} (${p.remote.account_name})`;
}

/** A folder name as a repository name: only letters, digits, `.`, `_`, `-`. */
export function repoName(folder: string): string {
  const n = folder.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[-.]+|[-.]+$/g, "");
  return n || "project";
}
