import { expect, it } from "vitest";

// Windows ignores case in file names, so "./Toasts" can load toasts.ts there
// and leave the window blank, while Linux finds the right file.
it("no two source files differ only by case or extension", () => {
  const names = Object.keys(import.meta.glob("./**/*.{ts,tsx}")).filter((f) => !/\.(test|d)\.ts$/.test(f));
  const seen = new Map<string, string>();
  const clashes: string[][] = [];
  for (const f of names) {
    const key = f.replace(/\.tsx?$/, "").toLowerCase();
    if (seen.has(key)) clashes.push([seen.get(key)!, f]);
    seen.set(key, f);
  }
  expect(names.length).toBeGreaterThan(20);
  expect(clashes).toEqual([]);
});
