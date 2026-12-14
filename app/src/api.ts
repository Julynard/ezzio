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
  ai_title: string | null;
  archived: boolean;
  pinned: boolean;
  hidden: boolean;
  group_ids: number[];
  unread_n: number | null;
};

export type HistoryPrompt = { session_id: string; project: string; text: string; at: string };

export type Item =
  | { kind: "prompt"; text: string; images: number; at: string | null }
  | { kind: "queued"; text: string; at: string | null }
  | { kind: "context"; reminders: number; hooks: number; other: number; labels: string[] }
  | { kind: "command"; command: string; exit: number | null; failed: boolean }
  | { kind: "edit"; path: string; added: number; removed: number }
  | { kind: "tools"; counts: [string, number][] }
  | { kind: "subagents"; types: string[] }
  | { kind: "reply"; text: string };

export type Turn = { prompt: Item | null; items: Item[] };
export type SubagentRun = { agent_type: string; description: string; path: string };
export type SessionDetail = { turns: Turn[]; subagents: SubagentRun[]; archived: boolean };

export type SearchHit = { session_id: string; kind: string; snippet: string };

export type Group = { id: number; name: string; color: string; count: number };

export type DeletePreview = { linux_distros: string[]; recycle_bin: boolean; running: string[]; archive_only: number };
export type DeleteReport = { deleted: string[]; refused_running: string[]; failed: [string, string][] };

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
  getSession: (id: string) => invoke<SessionDetail>("get_session", { id }),
  getSubagent: (id: string, n: number) => invoke<Turn[]>("get_subagent", { id, n }),
  search: (q: string) => invoke<SearchHit[]>("search", { q }),
  renameSession: (id: string, name: string | null) => invoke<void>("rename_session", { id, name }),
  setArchived: (ids: string[], on: boolean) => invoke<void>("set_archived", { ids, on }),
  setPinned: (id: string, on: boolean) => invoke<void>("set_pinned", { id, on }),
  setHidden: (ids: string[], on: boolean) => invoke<void>("set_hidden", { ids, on }),
  listGroups: () => invoke<Group[]>("list_groups"),
  createGroup: (name: string, color: string) => invoke<number>("create_group", { name, color }),
  renameGroup: (id: number, name: string) => invoke<void>("rename_group", { id, name }),
  deleteGroup: (id: number) => invoke<void>("delete_group", { id }),
  addToGroup: (group: number, ids: string[]) => invoke<void>("add_to_group", { group, ids }),
  removeFromGroup: (group: number, ids: string[]) => invoke<void>("remove_from_group", { group, ids }),
  resumeCommand: (id: string) => invoke<string>("resume_command_for", { id }),
  deletePreview: (ids: string[]) => invoke<DeletePreview>("delete_preview", { ids }),
  deleteSessions: (ids: string[]) => invoke<DeleteReport>("delete_sessions", { ids }),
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
