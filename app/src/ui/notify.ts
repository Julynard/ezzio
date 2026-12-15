// Short messages that say what just happened ("Archived 3 sessions").
// Kept outside React so any code can send one.
export type Toast = { id: number; text: string; tone: "ok" | "error" };

let list: Toast[] = [];
let next = 1;
const listeners = new Set<() => void>();
const change = (l: Toast[]) => { list = l; listeners.forEach((f) => f()); };

export const currentToasts = () => list;
export const onToasts = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f); }; };
export const closeToast = (id: number) => change(list.filter((t) => t.id !== id));

// The newest four are enough; older ones make way.
export function notify(text: string, tone: Toast["tone"] = "ok") {
  change([...list, { id: next++, text, tone }].slice(-4));
}

// Runs an action and reports it. Says whether it worked.
export async function act(f: () => Promise<unknown>, done: string): Promise<boolean> {
  try {
    await f();
    notify(done);
    return true;
  } catch (e) {
    notify(String(e), "error");
    return false;
  }
}

// "1 session", "3 sessions"
export const count = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;
