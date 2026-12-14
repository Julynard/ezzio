import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type SessionRow = {
  id: string;
  title: string;
  project: string;
  cwd: string | null;
  last_activity: string | null;
  org_ids: string[];
  prompts: number;
  running: boolean;
  from_archive: boolean;
  gone: boolean;
  unread_n: number | null;
};

export type HistoryPrompt = { session_id: string; project: string; text: string; at: string };

export type UnreadEntry = {
  session_id: string;
  title: string;
  project: string;
  account_org: string | null;
  stopped_at: string;
};

export type NumberedUnread = { n: number; entry: UnreadEntry };

export type ConnectItem = {
  label: string;
  settings_path: string;
  supported: boolean;
  installed: boolean;
  install_before: string;
  install_after: string;
  error: string | null;
};

export const api = {
  listSessions: () => invoke<SessionRow[]>("list_sessions"),
  sessionHistory: (id: string) => invoke<HistoryPrompt[]>("session_history", { id }),
  isLive: () => invoke<boolean>("is_live"),
  listUnread: () => invoke<NumberedUnread[]>("list_unread"),
  markRead: (sessionId: string) => invoke<void>("mark_read", { sessionId }),
  markAllRead: () => invoke<void>("mark_all_read"),
  connectPreview: () => invoke<ConnectItem[]>("connect_preview"),
  connectApply: (settingsPath: string, approvedBefore: string) =>
    invoke<string>("connect_apply", { settingsPath, approvedBefore }),
  disconnectPreview: (settingsPath: string) =>
    invoke<[string, string]>("disconnect_preview", { settingsPath }),
  disconnectApply: (settingsPath: string, approvedBefore: string) =>
    invoke<string>("disconnect_apply", { settingsPath, approvedBefore }),
};

export const onUnreadChanged = (cb: (all: NumberedUnread[]) => void): Promise<UnlistenFn> =>
  listen<NumberedUnread[]>("unread-changed", (e) => cb(e.payload));

export const onIndexChanged = (cb: () => void): Promise<UnlistenFn> => listen("index-changed", () => cb());

export const onLiveChanged = (cb: (live: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>("live-changed", (e) => cb(e.payload));

export const onDirsReady = (cb: () => void): Promise<UnlistenFn> => listen("dirs-ready", () => cb());

export function relativeTime(iso: string | null): string {
  if (!iso) return "";
  const s = Math.round((Date.now() - new Date(iso).getTime()) / 1000);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return new Date(iso).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
