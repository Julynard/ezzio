import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { SkillList, Switch } from "./skills/model";
import type { FileRow, LinkRow } from "./files/model";
import type { Machine } from "./machine/model";
import type { Exported, ImportDone, ImportPlan, Inventory } from "./transfer/model";

export type BackgroundTask = { tool_use_id: string; kind: string; description: string; started_at: string | null };

export type SessionRow = {
  id: string;
  title: string;
  project: string;
  cwd: string | null;
  last_activity: string | null;
  started_at: string | null;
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
  background: BackgroundTask[];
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

export type DeletePreview = { linux_distros: string[]; recycle_bin: boolean; running: string[]; archive_only: number; files: number };
export type DeleteReport = { deleted: string[]; refused_running: string[]; failed: [string, string][] };

export type TabInfo = {
  id: number;
  session_id: string | null;
  title: string;
  cwd: string | null;
  config_dir: string;
  alive: boolean;
  exit_code: number | null;
  started_at: string;
  skip_permissions: boolean;
  popped?: boolean;
  tool?: boolean;
};
export type SlashCommand = { name: string; description: string; source: string };
export type UsageWindow = { pct: number; resets_at: string | null };
export type TabStatus = {
  folder: string | null; branch: string | null; model: string | null; context_pct: number | null;
  five_hour: UsageWindow | null; seven_day: UsageWindow | null; minutes_left: number | null; resets_first: boolean;
  skill: [string, string] | null; background: number; as_of: string | null; org: string | null; share: number | null;
};
export type AccountUsage = {
  org: string; five_hour: UsageWindow | null; seven_day: UsageWindow | null; as_of: string;
  minutes_left: number | null; resets_first: boolean; used_today: number | null;
};
export type SessionUsage = { share: number | null; range: [number, number] | null; skills_used: string[] };
export type AddAccount = { name: string; share_setup: boolean; share_sessions: boolean };
export type AddPlan = { dir: string; steps: { label: string; argv: string[] }[] };
export type ConfigDirInfo = { path: string; label: string };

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

export type VaultStatus = { has_pin: boolean; unreadable: boolean; count: number; erased: number; working: boolean; open: boolean; wait: number };
export type HostKind = "github" | "gitlab" | "bitbucket" | "bitbucketserver" | "other";
export type RemoteInfo = { kind: HostKind; hostname: string; path: string; account_key: string; account_name: string; how: string; web_url: string | null; pr_repo: string | null };
export type Project = {
  path: string; name: string; folders: string[]; config_dir: string; place: string; last: string | null;
  probed: boolean; exists: boolean; git: boolean; url: string | null; remote: RemoteInfo | null;
  branch: string | null; upstream: boolean; ahead: number; behind: number; changed: number; commits: number | null;
  email: string | null; email_personal: boolean | null; label: "personal" | "work" | null;
  mismatch: "work-personal" | "personal-work" | null; suggest_email: string | null;
  ai: boolean[]; made: boolean; prs: number | null; prs_note: string | null;
};
export type GitAccount = { key: string; kind: HostKind; name: string; via: string; label: "personal" | "work" | null };
export type ProjectList = { projects: Project[]; accounts: GitAccount[]; busy: boolean; notes: string[] };
export type ConnectAsk = { place: string; path: string; host: "github" | "gitlab" | "bitbucket"; url: string | null; name: string; private: boolean; via: string };
export type ConnectPlan = { steps: string[]; files: string[]; file_count: number; blocked: string | null };
export type ConnectResult = { done: string[]; failed: [string, string] | null };
export type PiecesPlan = { claude_md: boolean; ignore_lines: string[]; check: boolean; prompt: string };
export type SecretRow = { id: string; kind: string; name: string; hint: string; found_at: string | null; places: { session_id: string; place: string; at: string | null }[] };

export const api = {
  listSessions: () => invoke<SessionRow[]>("list_sessions"),
  sessionHistory: (id: string) => invoke<HistoryPrompt[]>("session_history", { id }),
  getSession: (id: string) => invoke<SessionDetail>("get_session", { id }),
  getSubagent: (id: string, n: number) => invoke<Turn[]>("get_subagent", { id, n }),
  search: (q: string) => invoke<SearchHit[]>("search", { q }),
  renameSession: (id: string, name: string | null) => invoke<void>("rename_session", { id, name }),
  setArchived: (ids: string[], on: boolean) => invoke<void>("set_archived", { ids, on }),
  setPinned: (ids: string[], on: boolean) => invoke<void>("set_pinned", { ids, on }),
  setHidden: (ids: string[], on: boolean) => invoke<void>("set_hidden", { ids, on }),
  listGroups: () => invoke<Group[]>("list_groups"),
  createGroup: (name: string, color: string) => invoke<number>("create_group", { name, color }),
  renameGroup: (id: number, name: string) => invoke<void>("rename_group", { id, name }),
  deleteGroup: (id: number) => invoke<void>("delete_group", { id }),
  addToGroup: (group: number, ids: string[]) => invoke<void>("add_to_group", { group, ids }),
  removeFromGroup: (group: number, ids: string[]) => invoke<void>("remove_from_group", { group, ids }),
  resumeCommand: (id: string) => invoke<string>("resume_command_for", { id }),
  deletePreview: (ids: string[]) => invoke<DeletePreview>("delete_preview", { ids }),
  deleteSessions: (ids: string[], withFiles: boolean) => invoke<DeleteReport>("delete_sessions", { ids, withFiles }),
  openTab: (target: import("./term/tabs").TabTarget, cols: number, rows: number) => target.kind === "Setup"
    ? invoke<TabInfo>("open_setup_tab", { job: target.job, cols, rows })
    : invoke<TabInfo>("open_tab", { target, cols, rows }),
  checkMachine: (look: boolean) => invoke<Machine>("check_machine", { look }),
  installWsl: () => invoke<void>("install_wsl"),
  writeTab: (id: number, data: string) => invoke<void>("write_tab", { id, data }),
  resizeTab: (id: number, cols: number, rows: number) => invoke<void>("resize_tab", { id, cols, rows }),
  closeTab: (id: number) => invoke<void>("close_tab", { id }),
  listTabs: () => invoke<TabInfo[]>("list_tabs"),
  tabBacklog: (id: number) => invoke<string>("tab_backlog", { id }),
  popoutTab: (id: number, x: number | null, y: number | null) => invoke<void>("popout_tab", { id, x, y }),
  recentFolders: () => invoke<[string, string][]>("recent_folders"),
  configDirs: () => invoke<ConfigDirInfo[]>("config_dirs"),
  getSkipPermissions: () => invoke<boolean>("get_skip_permissions"),
  setSkipPermissions: (on: boolean) => invoke<void>("set_skip_permissions", { on }),
  listCommands: (configDir: string) => invoke<SlashCommand[]>("list_commands", { configDir }),
  savePastedImage: (tabId: number, bytes: number[], mime: string) => invoke<string>("save_pasted_image", { tabId, bytes, mime }),
  typeDroppedPaths: (tabId: number, paths: string[]) => invoke<void>("type_dropped_paths", { tabId, paths }),
  tabStatus: (id: number) => invoke<TabStatus>("tab_status", { id }),
  accountUsage: () => invoke<AccountUsage[]>("account_usage"),
  sessionUsage: (id: string) => invoke<SessionUsage>("session_usage", { id }),
  showMainWindow: () => invoke<void>("show_main_window"),
  recentCommands: () => invoke<string[]>("recent_commands"),
  listAccounts: () => invoke<import("./accounts/model").Account[]>("list_accounts"),
  setAccount: (org: string, name: string, color: string) => invoke<void>("set_account", { org, name, color }),
  setDefaultAccount: (org: string) => invoke<void>("set_default_account", { org }),
  listFolderRules: () => invoke<FolderRule[]>("list_folder_rules"),
  setupState: () => invoke<SetupState>("setup_state"),
  chooseDataDir: (path: string) => invoke<{ path: string; has_data: boolean }>("choose_data_dir", { path }),
  addSourceFolder: (path: string) => invoke<void>("add_source_folder", { path }),
  removeSourceFolder: (path: string) => invoke<void>("remove_source_folder", { path }),
  finishSetup: () => invoke<void>("finish_setup"),
  listFiles: (query: string, session: string | null = null) => invoke<FileRow[]>("list_files", { query, session }),
  listLinks: (query: string, session: string | null = null) => invoke<LinkRow[]>("list_links", { query, session }),
  canReadPhotos: () => invoke<boolean>("can_read_photos"),
  fileText: (id: number) => invoke<string>("file_text", { id }),
  fileBytes: (id: number) => invoke<ArrayBuffer>("file_bytes", { id }),
  openFile: (id: number, inFolder: boolean) => invoke<boolean>("open_file", { id, inFolder }),
  renameFile: (id: number, name: string) => invoke<void>("rename_file", { id, name }),
  deleteFiles: (ids: number[]) => invoke<void>("delete_files", { ids }),
  attachToSession: (ids: number[], session: string) => invoke<void>("attach_to_session", { ids, session }),
  attachFiles: (session: string, paths: string[]) => invoke<void>("attach_files", { session, paths }),
  addFilesToGroup: (group: number, ids: number[]) => invoke<void>("add_files_to_group", { group, ids }),
  cleanUpPreview: (days: number) => invoke<{ count: number; bytes: number }>("clean_up_preview", { days }),
  cleanUp: (days: number) => invoke<void>("clean_up", { days }),
  openLink: (url: string) => invoke<void>("open_link", { url }),
  listProjects: () => invoke<ProjectList>("list_projects"),
  refreshProjects: () => invoke<void>("refresh_projects"),
  fetchProject: (place: string, path: string) => invoke<void>("fetch_project", { place, path }),
  setRepoEmail: (place: string, path: string, email: string) => invoke<void>("set_repo_email", { place, path, email }),
  setGitLabel: (key: string, label: "personal" | "work" | null) => invoke<void>("set_git_label", { key, label }),
  emailIsFine: (path: string) => invoke<void>("email_is_fine", { path }),
  projectFolderPreview: (configDir: string, parent: string, name: string) => invoke<string>("project_folder_preview", { configDir, parent, name }),
  connectOptions: (place: string) => invoke<{ gh_user: string | null; aliases: string[] }>("connect_options", { place }),
  projectConnectPreview: (ask: ConnectAsk) => invoke<ConnectPlan>("project_connect_preview", { ask }),
  projectConnectRun: (ask: ConnectAsk) => invoke<ConnectResult>("project_connect_run", { ask }),
  piecesPreview: (place: string, path: string) => invoke<PiecesPlan>("pieces_preview", { place, path }),
  addPieces: (place: string, path: string) => invoke<string[]>("add_pieces", { place, path }),
  createProjectFolder: (configDir: string, parent: string, name: string) => invoke<string>("create_project_folder", { configDir, parent, name }),
  listSkills: (configDir: string) => invoke<SkillList>("list_skills", { configDir }),
  skillSessions: (configDir: string, names: string[]) => invoke<[string, string | null][]>("skill_sessions", { configDir, names }),
  skillSwitchPreview: (configDir: string, what: Switch, on: boolean) => invoke<{ path: string; before: string; after: string }>("skill_switch_preview", { configDir, what, on }),
  skillSwitchApply: (configDir: string, what: Switch, on: boolean, approvedBefore: string) => invoke<void>("skill_switch_apply", { configDir, what, on, approvedBefore }),
  openSkillFile: (path: string, inFolder: boolean) => invoke<void>("open_skill_file", { path, inFolder }),
  getAutostart: () => invoke<boolean>("get_autostart"),
  storageInfo: () => invoke<StorageInfo>("storage_info"),
  moveDataDir: (path: string) => invoke<void>("move_data_dir", { path }),
  setAutostart: (on: boolean) => invoke<void>("set_autostart", { on }),
  setFolderRule: (folder: string, org: string) => invoke<void>("set_folder_rule", { folder, org }),
  removeFolderRule: (folder: string) => invoke<void>("remove_folder_rule", { folder }),
  accountForFolder: (cwd: string) => invoke<string | null>("account_for_folder", { cwd }),
  addAccountPreview: (account: AddAccount) => invoke<AddPlan>("add_account_preview", { account }),
  addAccountApply: (account: AddAccount) => invoke<string>("add_account_apply", { account }),
  resumeAsAccount: (sessionId: string, org: string, cols: number, rows: number) =>
    invoke<{ tab: TabInfo; note: string | null }>("resume_as_account", { sessionId, org, cols, rows }),
  rediscover: () => invoke<void>("rediscover"),
  vaultStatus: () => invoke<VaultStatus>("vault_status"),
  setPin: (pin: string) => invoke<void>("set_pin", { pin }),
  unlockVault: (pin: string) => invoke<void>("unlock_vault", { pin }),
  lockVault: () => invoke<void>("lock_vault"),
  changePin: (old: string, next: string) => invoke<void>("change_pin", { old, new: next }),
  eraseProtected: () => invoke<void>("erase_protected"),
  listSecrets: () => invoke<SecretRow[]>("list_secrets"),
  revealSecret: (id: string) => invoke<string>("reveal_secret", { id }),
  copySecret: (id: string) => invoke<void>("copy_secret", { id }),
  forgetTrusted: (configDir: string, folder: string) => invoke<void>("forget_trusted", { configDir, folder }),
  clipboardRecent: () => invoke<ClipItem[]>("clipboard_recent"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  clipboardNow: () => invoke<{ image: boolean; text: string | null }>("clipboard_now"),
  clipboardCopy: (id: number) => invoke<void>("clipboard_copy", { id }),
  clipboardText: (id: number) => invoke<string>("clipboard_text", { id }),
  notASecret: (id: string) => invoke<void>("not_a_secret", { id }),
  protectText: (text: string) => invoke<void>("protect_text", { text }),
  protectFile: (id: number) => invoke<void>("protect_file", { id }),
  unprotectFile: (id: number) => invoke<void>("unprotect_file", { id }),
  transferInventory: () => invoke<Inventory>("transfer_inventory"),
  transferExport: (path: string, items: string[], orgs: string[]) => invoke<Exported>("transfer_export", { path, items, orgs }),
  transferPlan: (path: string) => invoke<ImportPlan>("transfer_plan", { path }),
  transferImport: (path: string, items: [string, string][]) => invoke<ImportDone>("transfer_import", { path, items }),
  quitApp: () => invoke<void>("quit_app"),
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


export const onDirsReady = (cb: () => void): Promise<UnlistenFn> => listen("dirs-ready", () => cb());

export function relativeTime(iso: string | null): string {
  if (!iso) return "";
  const s = Math.round((Date.now() - new Date(iso).getTime()) / 1000);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return new Date(iso).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export const onPtyOutput = (cb: (id: number, data: string) => void): Promise<UnlistenFn> =>
  listen<{ id: number; data: string }>("pty-output", (e) => cb(e.payload.id, e.payload.data));

export const onPtyExit = (cb: (id: number, code: number | null) => void): Promise<UnlistenFn> =>
  listen<{ id: number; code: number | null }>("pty-exit", (e) => cb(e.payload.id, e.payload.code));

export const onFilesChanged = (cb: () => void): Promise<UnlistenFn> => listen("files-changed", () => cb());

export const onProjectsChanged = (cb: () => void): Promise<UnlistenFn> => listen("projects-changed", () => cb());
export const onVaultChanged = (cb: () => void): Promise<UnlistenFn> => listen("vault-changed", () => cb());

export const onTabsChanged = (cb: () => void): Promise<UnlistenFn> => listen("tabs-changed", () => cb());

export const onQuitRequested = (cb: () => void): Promise<UnlistenFn> => listen("quit-requested", () => cb());

export const onUsageChanged = (cb: () => void): Promise<UnlistenFn> => listen("usage-changed", () => cb());

// Claude Code's "trust this folder" question, answered or remembered by Ezzio (trust_cmds.rs).
export type TrustEvent = { id: number; config_dir: string; folder: string };
export const onTrustAnswered = (cb: (e: TrustEvent) => void): Promise<UnlistenFn> => listen<TrustEvent>("trust-answered", (e) => cb(e.payload));
export const onTrustRemembered = (cb: (e: TrustEvent) => void): Promise<UnlistenFn> => listen<TrustEvent>("trust-remembered", (e) => cb(e.payload));

// Recent clipboard text, kept in memory by the backend (clipboard.rs).
export type ClipItem = { id: number; preview: string; chars: number; at: number };
export const onClipboardChanged = (cb: () => void): Promise<UnlistenFn> => listen("clipboard-changed", () => cb());

// First-run setup (see setup_cmds.rs).
export type StorageInfo = {
  data_dir: string | null;
  size: number;
  drives: { root: string; free: number }[];
};

export type SetupState = {
  setup_done: boolean;
  data_dir: string | null;
  suggested: string;
  drives: { root: string; free: number }[];
  extra_folders: string[];
};

// New sessions in `folder` or below it use `org` (see accounts.rs).
export type FolderRule = { folder: string; org: string };

export const onAccountsChanged = (cb: () => void): Promise<UnlistenFn> => listen("accounts-changed", () => cb());
