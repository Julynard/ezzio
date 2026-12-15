// Pure helpers for the New session dialog: existing projects to pick from,
// and where a new project folder goes.

/** The home folder of an account's config dir, as its sessions see it. */
export function homeOf(configDir: string): string {
  const wsl = configDir.match(/^\\\\wsl(?:\.localhost|\$)\\[^\\]+(\\.*)$/i);
  const inner = wsl ? wsl[1].replace(/\\/g, "/") : configDir;
  const sep = wsl ? "/" : "\\";
  const cut = inner.lastIndexOf(sep);
  return cut > 0 ? inner.slice(0, cut) : inner;
}

const parentOf = (p: string): string | null => {
  const t = p.replace(/[\\/]+$/, "");
  const cut = Math.max(t.lastIndexOf("/"), t.lastIndexOf("\\"));
  return cut > 0 ? t.slice(0, cut) : null;
};

const inside = (p: string, folder: string) => p === folder || p.startsWith(folder + "/") || p.startsWith(folder + "\\");

/**
 * Where a new project folder goes for an account. Its folder rule when it has
 * one (of several, the one holding most of `paths`). Else the folder holding
 * most of these projects (newest first) inside `home`, never one ruled for
 * another account (`others`); else `home`.
 */
export function defaultParent(paths: string[], home: string, own: string[] = [], others: string[] = []): string {
  if (own.length) {
    let best = own[0];
    let most = -1;
    for (const f of own) {
      const n = paths.filter((p) => inside(p, f)).length;
      if (n > most) { best = f; most = n; }
    }
    return best;
  }
  const counts = new Map<string, number>();
  for (const p of paths) {
    const parent = parentOf(p);
    if (!parent || !inside(parent, home) || others.some((f) => inside(parent, f))) continue;
    counts.set(parent, (counts.get(parent) ?? 0) + 1);
  }
  let best = home;
  let most = 0;
  for (const [parent, n] of counts) if (n > most) { best = parent; most = n; }
  return best;
}

/** Text that is a folder path rather than a search: `/…`, `~…`, `C:\…`. */
export const isTypedPath = (t: string): boolean => /^(\/|~|[A-Za-z]:[\\/])/.test(t.trim());

/** Projects matching the search, each folder once, in the order given. */
export function pickProjects<T extends { path: string; name: string; place?: string }>(list: T[], query: string): T[] {
  const q = query.trim().toLowerCase();
  const seen = new Set<string>();
  return list.filter((p) => {
    // The same path in two WSL distros is two folders.
    const key = `${p.place ?? ""}\n${p.path}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return !q || p.name.toLowerCase().includes(q) || p.path.toLowerCase().includes(q);
  });
}
