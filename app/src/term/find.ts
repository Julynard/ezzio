// Text search inside a clean transcript (the "Whole session" find scope).
import type { Item, Turn } from "../api";

function itemText(i: Item): string {
  switch (i.kind) {
    case "prompt":
    case "queued":
    case "reply":
      return i.text;
    case "command":
      return i.command;
    case "edit":
      return i.path;
    case "tools":
      return i.counts.map(([n]) => n).join(" ");
    case "subagents":
      return i.types.join(" ");
    case "context":
      return i.labels.join(" ");
  }
}

// Indices of turns whose prompt or items contain q (any case). Blank q: all turns.
export function turnsMatching(turns: Turn[], q: string): number[] {
  const needle = q.trim().toLowerCase();
  return turns
    .map((t, n) => ({ t, n }))
    .filter(({ t }) => !needle || [t.prompt, ...t.items].some((i) => i && itemText(i).toLowerCase().includes(needle)))
    .map(({ n }) => n);
}

// Splits text into plain and matching parts, for marking hits.
export function highlight(text: string, q: string): { text: string; hit: boolean }[] {
  const needle = q.toLowerCase();
  if (!needle) return [{ text, hit: false }];
  const out: { text: string; hit: boolean }[] = [];
  const lower = text.toLowerCase();
  let at = 0;
  for (let i = lower.indexOf(needle); i !== -1; i = lower.indexOf(needle, i + needle.length)) {
    if (i > at) out.push({ text: text.slice(at, i), hit: false });
    out.push({ text: text.slice(i, i + needle.length), hit: true });
    at = i + needle.length;
  }
  if (at < text.length) out.push({ text: text.slice(at), hit: false });
  return out;
}
