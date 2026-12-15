// Pure logic behind Files, photos & links.
import { dateLabel, type When } from "../hub/model";

export type FileRow = {
  id: number;
  session_id: string;
  kind: "photo" | "doc" | "paste" | "edited";
  name: string;
  origin: string | null;
  size: number;
  added: number;
  removed: number;
  message: string;
  at: string | null;
  group_ids: number[];
  why: string | null;
  // Encrypted whole: shown only with the PIN.
  locked: boolean;
};
export type LinkRow = { session_id: string; url: string; title: string; source: "you" | "claude" | "web"; at: string | null };

// What a file needs to know about its session.
export type SessionInfo = { title: string; project: string; orgIds: string[]; hidden: boolean; groupIds: number[] };

export type Kind = "all" | FileRow["kind"] | "links" | "protected";
export const KINDS: { id: Kind; label: string }[] = [
  { id: "all", label: "All files" },
  { id: "photo", label: "Photos" },
  { id: "doc", label: "Documents" },
  { id: "paste", label: "Pastes" },
  { id: "edited", label: "Files Claude edited" },
  { id: "links", label: "Links" },
  { id: "protected", label: "Protected" },
];
export const KIND_LABEL: Record<FileRow["kind"], string> = { photo: "Photo", doc: "Document", paste: "Paste", edited: "Edited file" };
export const FROM: Record<LinkRow["source"], string> = { you: "You", claude: "Claude", web: "Web lookup" };

export type FileFilters = { org: string | null; project: string | null; group: number | null; when: When; session: string | null };
export const NO_FILTERS: FileFilters = { org: null, project: null, group: null, when: "any", session: null };

// Files and links of one account, project, group or time. A file is in a
// group by itself or through its session. Hidden sessions' files stay hidden.
export function narrowFiles<T extends { session_id: string; at: string | null; group_ids?: number[] }>(
  rows: T[], f: FileFilters, sessions: Map<string, SessionInfo>, now = new Date(),
): T[] {
  const days = { any: null, today: 0, "7d": 6, "30d": 29 }[f.when];
  const from = days === null ? null : new Date(now.getFullYear(), now.getMonth(), now.getDate() - days);
  return rows.filter((r) => {
    const s = sessions.get(r.session_id);
    if (s?.hidden) return false;
    if (f.session !== null && r.session_id !== f.session) return false;
    if (f.org !== null && !s?.orgIds.includes(f.org)) return false;
    if (f.project !== null && s?.project !== f.project) return false;
    if (f.group !== null && !r.group_ids?.includes(f.group) && !s?.groupIds.includes(f.group)) return false;
    return !from || (r.at !== null && new Date(r.at) >= from);
  });
}

export function byDate<T extends { at: string | null }>(rows: T[], now = new Date()): { label: string; rows: T[] }[] {
  const out: { label: string; rows: T[] }[] = [];
  for (const r of rows) {
    const label = dateLabel(r.at, now);
    const last = out[out.length - 1];
    if (last?.label === label) last.rows.push(r);
    else out.push({ label, rows: [r] });
  }
  return out;
}

export function sizeText(bytes: number): string {
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 ** 2) return `${Math.round(bytes / 1024)} KB`;
  return bytes < 1024 ** 3 ? `${(bytes / 1024 ** 2).toFixed(1)} MB` : `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}

const TEXT = /\.(txt|md|log|csv|tsv|json|xml|ya?ml|toml|html?|css|jsx?|tsx?|mjs|py|rs|go|php|rb|java|c|h|cpp|cs|sh|ps1|sql|vue|ini|conf|env)$/i;
// Whether the file can be shown and copied as text.
export const isText = (f: FileRow) => f.kind === "paste" || (f.kind === "doc" && TEXT.test(f.origin ?? f.name));

// "https://www.github.com/a/b/" → "github.com/a/b"
export const shortUrl = (url: string) => url.replace(/^https?:\/\/(www\.)?/, "").replace(/\/$/, "");
const hostOf = (url: string) => shortUrl(url).split(/[/?#]/)[0].replace(/^.*@/, "").replace(/:\d+$/, "").toLowerCase();

// The link's own title, or one read from well-known addresses.
export function linkTitle(l: { url: string; title: string }): string {
  if (l.title) return l.title;
  const path = shortUrl(l.url).split(/[?#]/)[0].split("/").slice(1).filter(Boolean);
  if (/(^|\.)(github|gitlab)\.com$/.test(hostOf(l.url)) && path.length >= 2) {
    const repo = `${path[0]}/${path[1]}`;
    const rest = path[2] === "-" ? path.slice(3) : path.slice(2);
    const what = { pull: "Pull request", merge_requests: "Merge request", issues: "Issue" }[rest[0] ?? ""];
    if (what && /^\d+$/.test(rest[1] ?? "")) return `${what} #${rest[1]} · ${repo}`;
    if (rest[0] === "commit" && rest[1]) return `Commit ${rest[1].slice(0, 7)} · ${repo}`;
    return rest.length ? `${rest[rest.length - 1]} · ${repo}` : repo;
  }
  return shortUrl(l.url);
}

const SITES: [RegExp, string][] = [
  [/(^|\.)github\.com$/, "GitHub"],
  [/(^|\.)gitlab\.com$/, "GitLab"],
  [/(^|\.)bitbucket\.org$/, "Bitbucket"],
  [/(^|\.)atlassian\.net$/, "Jira & Confluence"],
  [/^(docs|drive|sheets)\.google\.com$/, "Google Docs & Drive"],
  [/(^|\.)(youtube\.com|youtu\.be)$/, "YouTube"],
];
export function siteOf(url: string): string {
  const h = hostOf(url);
  if (h === "claude.ai") return /\/(artifact|artifacts|public\/artifacts)\b/.test(url) ? "Claude artifacts" : "Claude";
  return SITES.find(([re]) => re.test(h))?.[1] ?? "Docs & articles";
}

export type Link = LinkRow & { sessions: string[] };
// Each address once (its newest mention, the best title), grouped by site.
// The biggest sites come first and everything else last.
export function groupLinks(rows: LinkRow[]): { site: string; links: Link[] }[] {
  const byUrl = new Map<string, Link>();
  for (const r of rows) {
    const key = shortUrl(r.url);
    const known = byUrl.get(key);
    if (!known) byUrl.set(key, { ...r, sessions: [r.session_id] });
    else {
      if (!known.sessions.includes(r.session_id)) known.sessions.push(r.session_id);
      if (!known.title) known.title = r.title;
    }
  }
  const sites = new Map<string, Link[]>();
  for (const l of byUrl.values()) sites.set(siteOf(l.url), [...(sites.get(siteOf(l.url)) ?? []), l]);
  const rest = (s: string) => Number(s === "Docs & articles");
  return [...sites].map(([site, links]) => ({ site, links })).sort((a, b) => rest(a.site) - rest(b.site) || b.links.length - a.links.length);
}

/** A file's extension for its card (`.ts`), or "" when it has none or a long one. */
export function fileExt(name: string): string {
  const m = name.match(/[^.](\.[A-Za-z0-9]{1,6})$/);
  return m ? m[1].toLowerCase() : "";
}
