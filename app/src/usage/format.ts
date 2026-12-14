// Wording for usage numbers (percentages and times only, never tokens).

export function minutesText(m: number): string {
  if (m < 1) return "less than a minute";
  const h = Math.floor(m / 60);
  const min = Math.round(m % 60);
  if (h === 0) return `${min} min`;
  return min ? `${h} h ${min} min` : `${h} h`;
}

export function asOfText(at: string, now = new Date()): string {
  const s = Math.round((now.getTime() - new Date(at).getTime()) / 1000);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function barTone(pct: number): "ok" | "warn" | "hot" {
  return pct >= 80 ? "hot" : pct >= 60 ? "warn" : "ok";
}

// The banner shown while a session is using a skill.
export function skillBanner(current: [string, string] | null, now = new Date()): string | null {
  if (!current) return null;
  return `Using skill · ${current[0]} · started ${asOfText(current[1], now)}`;
}
