export type Option = {
  value: string;
  label: string;
  // Small text at the right, such as a count.
  hint?: string;
  // A colour dot before the label (accounts).
  color?: string;
};

// Options whose label has every typed word, in their usual order.
export function matchOptions(options: Option[], typed: string): Option[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  return options.filter((o) => words.every((w) => o.label.toLowerCase().includes(w)));
}
