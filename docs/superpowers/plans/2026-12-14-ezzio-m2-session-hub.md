# Ezzio M2: Session hub. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The main window looks like the mockup (`docs/design/mockup/Main.dc.html`) and becomes a real session hub: a stored index of every session, live status, clean transcripts, fuzzy search, a transcript archive that survives Claude Code's 30-day cleanup, prompts of deleted sessions, and organising (rename, groups, archive, pin, hide, delete).

**Architecture:** New core modules keep all logic testable in WSL: `index` (SQLite + FTS5 store in `ezzio.db`), `scan` (incremental, stat-based), `archive`, `history`, `transcript`, `organize`, `trash`. The Tauri app gets a background scanner thread that polls every 5 s and emits `index-changed`; every UI read goes to the index, never to a full re-parse. The React UI is rebuilt as the mockup's three panes with bundled fonts.

**Tech Stack:** as M1, plus `@fontsource/inter`, `@fontsource/space-grotesk`, `@fontsource/jetbrains-mono` (OFL, bundled), `vitest` for pure UI logic, `trash` crate (Windows Recycle Bin for native Windows paths only), `urlencoding` for `.trashinfo` paths.

**Spec:** `docs/superpowers/specs/2026-12-13-ezzio-design.md` (§5.1, §5.4, §5.5, §5.6 first bullet, §5.9, §9). Format facts from the spikes: `docs/notes.md`.

## Global Constraints

- Ezzio never sends session content anywhere; no network calls. Fonts are bundled files, never Google Fonts links.
- Ezzio never writes to Claude Code session files. Delete moves a file to a trash; it never edits one.
- UI shows percentages, never raw token counts.
- Look (§9): dark UI; Inter for text, Space Grotesk for headings, JetBrains Mono for code; accent `#E8964A`; mockup colours: page `#0F1115`, header `#13161B`, panel `#1A1E26`, line `#23272F`, line 2 `#2A2F39`, text `#E6E8EC`, muted `#9097A3`, running `#4CC38A`, gone `#5A606B`.
- No dead buttons: anything from a later milestone is hidden, not shown disabled.
- Respect reduced motion.
- The repo is public: fixtures are made up. No real titles, prompts, paths or agent descriptions.
- Work happens on `main` (author's rule for this repo); no branches or worktrees.

## Review Focus

1. **First scan over a slow `\\wsl.localhost` path with thousands of files:** the window stays responsive and fills in; the next scan re-parses nothing unchanged. Test: Task 3 `second_scan_parses_nothing_unchanged`.
2. **A session file that grows while it is indexed:** re-indexing replaces its search rows rather than adding duplicates. Test: Task 6 `reindex_replaces_search_rows`.
3. **Search text with FTS syntax** (`"`, `*`, `-`, `AND`, `(`, `:`): treated as plain text, no SQL error. Test: Task 6 `search_with_fts_syntax_does_not_error`.
4. **Delete when the file is already gone or the session is running:** a gone file still leaves Ezzio cleanly; a running session is refused. Tests: Task 8 `delete_missing_file_still_removes_from_ezzio`, `delete_refuses_running`.
5. **The same session reachable through two config dirs** (the shared `projects/` symlink from the spike): one row, not two. Test: Task 3 `same_session_in_two_dirs_is_one_row`.

## Rulings made while planning (carry into the ledger)

- Delete target: a `\\wsl.localhost` file sent to the Windows Recycle Bin is **deleted for good** (checked 2026-12-14). WSL files therefore go to the distro's freedesktop trash (`~/.local/share/Trash/files` + `info/*.trashinfo`), moved by rename through the UNC path (also checked). Native Windows paths use the Recycle Bin. The confirm text names the real place.
- Delete also removes Ezzio's archived copy and search rows, and records the id as hidden so `history.jsonl` prompts don't bring it back. "Hide from Ezzio only" keeps the file and the copy.
- Data (DB, `archive/`) stays in the Tauri app data dir until M4 adds the folder picker (same as M1).
- Hidden in M2: account switcher, + Add account, usage bars, "Used today", "used ~N%", Resume as, Open in Ezzio terminal, Projects/Files/Skills/Office tabs, attachments, "Skills used". The "Also delete N attachments" checkbox waits for M5. "Pin to tray" is labelled "Pin" (flag + Pinned filter now; tray use in M3).
- Extra filters beyond §5.1: **Archived** (archive hides from default lists, so it needs a way back) and **Hidden** (shown only when its count > 0, with Unhide).
- Account badges: until M4 names accounts, a badge shows the org id's first 4 characters, coloured from a fixed palette by org id.
- Detail shows the latest turn; "Show all N turns" expands (mockup: "Transcript · latest turn").
- Search text per session is capped at 200 KB (prompts first, then replies) to bound the DB.
- A file is re-indexed at most every 15 s, so a busy running session isn't re-parsed every poll.
- Header tabs: Sessions only, plus a gear button that opens the M1 Connect screen as Settings.
- Spec §7 step 9 is updated: closing the window minimizes (author's choice, 2026-12-14).

---

### Task 1: Mockup look and three-pane shell

**Files:**
- Modify: `app/package.json` (deps `@fontsource/inter`, `@fontsource/space-grotesk`, `@fontsource/jetbrains-mono`; dev dep `vitest`; script `"test": "vitest run"`)
- Create: `app/src/fonts.ts` (imports `@fontsource/inter/{400,500,600}.css`, `@fontsource/space-grotesk/{500,600}.css`, `@fontsource/jetbrains-mono/400.css`)
- Replace: `app/src/styles.css` with mockup tokens (Global Constraints colours) and pane layout
- Create: `app/src/shell/Header.tsx`, `app/src/hub/Hub.tsx`, `app/src/hub/Sidebar.tsx`, `app/src/hub/SessionList.tsx`, `app/src/hub/Detail.tsx`, `app/src/hub/model.ts`, `app/src/hub/model.test.ts`
- Modify: `app/src/App.tsx` (Header + Hub; gear opens `screens/Connect.tsx` as Settings)
- Create: `THIRD_PARTY_NOTICES.md` (the three font families, SIL OFL 1.1, copyright lines from each package's `LICENSE`)
- Modify: spec §7 step 9 ("Closing the window minimizes to the taskbar; sessions keep running. Quit is in the tray menu and asks first if sessions are running.")

**Interfaces:**
- Produces (`model.ts`):
  - `type Status = "running" | "unread" | "done" | "gone"`
  - `type Filter = "all" | "unread" | "running" | "pinned" | "gone" | "archived" | "hidden"`
  - `type HubRow = { id: string; title: string; aiTitle: string | null; project: string; lastActivity: string | null; orgIds: string[]; status: Status; unreadN: number | null; pinned: boolean; archived: boolean; hidden: boolean; groupIds: number[] }`
  - `filterRows(rows: HubRow[], f: Filter, groupId: number | null, project: string | null): HubRow[]`: `all` and every non-archived/hidden filter exclude archived and hidden rows; `archived` shows only archived (not hidden); `hidden` shows only hidden.
  - `filterCounts(rows: HubRow[]): Record<Filter, number>`
  - `projectCounts(rows: HubRow[]): { project: string; count: number }[]` (most first, then name)
  - `orgBadge(orgId: string): { label: string; fg: string; bg: string; border: string }` (label = first 4 chars; colour from palette `[#5B8DEF blue, #E8964A orange, #4CC38A green, #C084FC purple]` by a stable hash of the id)
  - `statusLabel(s: Status): string` → `Running`, `Done · unread`, `Done`, `Transcript deleted`

- [ ] **Step 1: Write failing tests** in `model.test.ts`:
  - `filterCounts` on rows `[running, unread, done+pinned, gone, archived, hidden]` gives `{all:4, running:1, unread:1, pinned:1, gone:1, archived:1, hidden:1}`.
  - `filterRows(rows, "all", null, null)` excludes the archived and hidden rows; `"archived"` returns only the archived one.
  - `filterRows(rows, "all", 2, null)` keeps only rows whose `groupIds` include 2; `project: "shop"` keeps only that project.
  - `projectCounts` orders `[{a,2},{b,2},{c,1}]` by count then name.
  - `orgBadge("f00dcafe-…")` returns label `"f00d"`, and the same colours on every call.
- [ ] **Step 2:** `cd app && npm install && npm test`. Expected: FAIL (module missing).
- [ ] **Step 3:** Implement `model.ts`. Build the shell from the mockup: header (bell + "Ezzio" in Space Grotesk 17 px, Sessions tab, search box with placeholder "Search sessions, prompts and replies" and a `Ctrl K` hint, Live dot, gear), sidebar (filters with counts; Groups section with "+" and the hint "Drag sessions here. A session can be in several groups."; Projects with counts), list (dot by status: running `#4CC38A`, unread `#E8964A`, gone `#5A606B`; title; `project · time · status`; badges), detail (badges, status, title, `project · time · N turns`, actions row filled in later tasks). Until Task 3, map M1 `list_sessions` rows to `HubRow` (status `unread` if `unread_n`, else `done`).
- [ ] **Step 4:** `npm test` → PASS; `npm run build` → no errors.
- [ ] **Step 5: Prove in the running app** (Windows, `tauri dev`): screenshot shows the three panes, bundled fonts (no request to fonts.googleapis.com in the WebView2 network log), filter counts match the list. Keep screenshots out of the repo.
- [ ] **Step 6: Commit** `feat(ui): mockup look and three-pane session hub shell`.

### Task 2: Session status and listing safety

**Files:**
- Modify: `crates/ezzio-core/src/session.rs`, `crates/ezzio-core/tests/session.rs`, `crates/ezzio-core/tests/sources.rs`
- Create fixtures: `tests/fixtures/sessions/waiting-tool.jsonl`, `waiting-prompt.jsonl`; a project folder fixture with `<id>.jsonl` plus `<id>/subagents/agent-x.jsonl` and `agent-x.meta.json`

**Interfaces:**
- Produces: `SessionSummary.waiting_on_claude: bool` (true when the last main-chain message is a user prompt, a tool result, or an assistant message whose `stop_reason` is not `end_turn`); `pub enum SessionStatus { Running, Done }`; `pub fn session_status(waiting: bool, last_activity: Option<DateTime<Utc>>, now: DateTime<Utc>) -> SessionStatus` (Running only if waiting and last activity is under `RUNNING_WINDOW = 10 min` ago).

- [ ] **Step 1: Failing tests:** `waiting_after_tool_use` (last assistant `stop_reason: "tool_use"` → true), `waiting_after_new_prompt` (end_turn then a new user prompt → true), `not_waiting_after_end_turn`, `sidechain_lines_do_not_change_waiting`, `status_running_when_recent_and_waiting` (3 min → Running), `status_done_when_stale` (30 min → Done), `subagent_files_are_not_sessions` (`list_session_files` returns only `<id>.jsonl`).
- [ ] **Step 2:** `cargo test -p ezzio-core` → FAIL (field and function missing).
- [ ] **Step 3:** Implement in `parse_session` and `session.rs`.
- [ ] **Step 4:** `cargo test -p ezzio-core` → all pass.
- [ ] **Step 5: Commit** `feat(core): running status and sub-agent-safe listing`.

### Task 3: Stored index, transcript archive and live scanning

**Files:**
- Create: `crates/ezzio-core/src/index.rs`, `src/scan.rs`, `src/archive.rs`; tests `tests/index.rs`, `tests/scan.rs`
- Create: `app/src-tauri/src/scanner.rs`; Modify: `lib.rs` (`list_sessions` reads the index; drop the parse cache from `state.rs`), `api.ts`, `hub/Hub.tsx`

**Interfaces:**
- Produces:
  - `pub struct FileStamp { pub mtime_ms: i64, pub size: u64 }`
  - `pub struct Index` with `open(path: &Path) -> Result<Index, CoreError>` (tables `sessions`, `search` = FTS5 `tokenize='trigram'`; later tasks add `session_meta`, `groups`, `group_members`, `history_prompts`)
  - `Index::needs_update(&self, path: &str, stamp: &FileStamp, now: DateTime<Utc>) -> Result<bool, CoreError>` (false if stamp unchanged, or if indexed under 15 s ago)
  - `Index::upsert_session(&self, s: &IndexedSession) -> Result<(), CoreError>`
  - `Index::mark_missing(&self, live_paths: &HashSet<String>, config_dir: &str) -> Result<u32, CoreError>` (rows of that dir not in `live_paths` get `source = archive`)
  - `Index::list(&self) -> Result<Vec<IndexedSession>, CoreError>`
  - `pub struct IndexedSession { id, config_dir, path, archive_path: Option<String>, from_archive: bool, project, cwd, title, title_is_ai, org_ids: Vec<String>, started_at, last_activity, prompts: u32, waiting_on_claude: bool, stamp: FileStamp }`
  - `pub fn archive_copy(src: &Path, archive_root: &Path, config_key: &str, project_dir: &str, id: &str) -> Result<PathBuf, CoreError>` (copies only when size or mtime differs; never touches `src`)
  - `pub fn config_key(dir: &ConfigDir) -> String` (stable, filesystem-safe: `wsl-Ubuntu-home-nardo-.claude` style)
  - `pub fn scan_dir(index: &Index, archive_root: &Path, dir: &ConfigDir, now: DateTime<Utc>) -> Result<ScanReport, CoreError>`; `pub struct ScanReport { pub parsed: u32, pub missing: u32 }`
- App: `scanner::start(app)` polls every 5 s over all dirs, emits `index-changed` when `parsed + missing > 0`, sets a `live: bool` the header shows. Rows are de-duplicated by session id, keeping the live file over an archived one and the newest `last_activity`.

- [ ] **Step 1: Failing tests:** `fts5_is_available` (create the `search` table and `MATCH` one row), `upsert_then_list_round_trips`, `needs_update_false_when_stamp_same`, `needs_update_throttled_within_15s`, `archive_copy_skips_identical_and_never_writes_source` (source bytes and mtime unchanged), `second_scan_parses_nothing_unchanged` (scan twice → second `parsed == 0`), `deleted_original_falls_back_to_archive` (remove the source file, rescan → row kept, `from_archive == true`), `same_session_in_two_dirs_is_one_row`.
- [ ] **Step 2:** `cargo test -p ezzio-core` → FAIL.
- [ ] **Step 3:** Implement. `scan_dir` stats every file, parses only when `needs_update`, archives then upserts in one transaction per file.
- [ ] **Step 4:** `cargo test -p ezzio-core` → all pass.
- [ ] **Step 5: Running app:** list fills from the index; Live dot shows; start a headless prompt and watch its row go Running then Done (with unread) without a manual refresh.
- [ ] **Step 6: Commit** `feat: stored session index, transcript archive and live scanning`.

### Task 4: Prompts of deleted sessions (`history.jsonl`)

**Files:**
- Create: `crates/ezzio-core/src/history.rs`, `tests/history.rs`, fixture `tests/fixtures/history/history.jsonl` (made-up lines with keys `display`, `pastedContents`, `project`, `sessionId`, `timestamp` in ms, plus one malformed line)
- Modify: `index.rs` (table `history_prompts`), `scan.rs`, app `list_sessions`

**Interfaces:**
- Produces: `pub struct HistoryPrompt { pub session_id: String, pub project: String, pub text: String, pub at: DateTime<Utc> }`; `pub fn read_history(path: &Path) -> Result<Vec<HistoryPrompt>, CoreError>`; `Index::replace_history(&self, config_dir: &str, prompts: &[HistoryPrompt])`; `Index::prompts_only(&self) -> Result<Vec<IndexedSession>, CoreError>` (ids with history prompts and no row in `sessions`, title = first prompt cut like M1 titles; the app shows them with status `gone`).

- [ ] **Step 1: Failing tests:** `history_skips_malformed_lines`, `history_reads_ms_timestamps`, `prompts_only_excludes_sessions_with_transcripts` (live or archived), `prompts_only_excludes_hidden_ids` (once Task 7's hidden flag exists, this test is extended there; here it checks ids with transcripts only).
- [ ] **Step 2:** FAIL. **Step 3:** Implement; scan re-reads `history.jsonl` only when its stamp changes.
- [ ] **Step 4:** `cargo test -p ezzio-core` → pass. App: "Deleted · prompts only" filter lists them; detail shows the mockup card "Transcript deleted by Claude Code" with its text, then the prompts.
- [ ] **Step 5: Commit** `feat: show prompts of sessions Claude Code deleted`.

### Task 5: Clean transcripts and the sub-agent panel

**Files:**
- Create: `crates/ezzio-core/src/transcript.rs`, `tests/transcript.rs`, fixture `tests/fixtures/transcripts/clean.jsonl` (+ a `<id>/subagents/` pair)
- Create: `app/src/hub/Transcript.tsx`; Modify: `Detail.tsx`, app `lib.rs` (command `get_session(id) -> SessionDetail`)

**Interfaces:**
- Produces:
  - `pub struct Turn { pub prompt: Option<Item>, pub items: Vec<Item> }`
  - `#[serde(tag = "kind")] pub enum Item { Prompt { text, images: u32, at }, Queued { text, at }, Context { reminders: u32, hooks: u32, other: u32, labels: Vec<String> }, Command { command: String, exit: Option<i32>, failed: bool }, Edit { path: String, added: u32, removed: u32 }, Tools { counts: Vec<(String, u32)> }, Subagents { types: Vec<String> }, Reply { text } }`
  - `pub fn read_transcript(path: &Path) -> Result<Vec<Turn>, CoreError>`
  - `pub struct SubagentRun { pub agent_type: String, pub description: String, pub path: PathBuf }`; `pub fn subagent_runs(session_file: &Path) -> Vec<SubagentRun>` (reads `<dir>/<id>/subagents/*.meta.json`: `agentType`, `description`)
  - `pub fn search_texts(turns: &[Turn]) -> Vec<(TextKind, String)>` with `TextKind::{Prompt, Reply}`
- Record rules (from real data, field names only):
  - Prompt: `type:user`, not `isSidechain`, not `isMeta`, `origin.kind == "human"` or no origin, content a string or `text` blocks; `image` blocks counted. Text starting `<command-name>` shows as `/name args`.
  - Queued: `type:attachment`, `attachment.type == "queued_command"`, `attachment.origin.kind == "human"`; `prompt` is a string or a list of text blocks. `task-notification` origins go to Context.
  - Context (consecutive runs collapse into one item): user text containing `<system-reminder>`, `isMeta` users, `isCompactSummary` users, `origin.kind` other than human, attachments `hook_success` / `hook_additional_context` (label = `hookName`), `<local-command-stdout>` / caveat text. Other attachment types are ignored.
  - Command: assistant `tool_use` with `name == "Bash"` (`input.command`), matched to the `tool_result` with the same `tool_use_id`: `is_error` false → `exit: Some(0)`; true → `exit` from `Exit code (\d+)` in its text, else `None` with `failed: true`.
  - Edit: `tool_use` `Edit` / `Write` / `MultiEdit`; the result row's `toolUseResult.structuredPatch[].lines` counts lines starting `+` / `-`; a `Write` with `toolUseResult.type == "create"` counts `content` lines as added.
  - Tools: other `tool_use` names, consecutive ones counted by name.
  - Subagents: `tool_use` `Agent` (`input.subagent_type`).
  - Reply: assistant `text` blocks, main chain only.

- [ ] **Step 1: Failing tests:** `prompt_and_reply_make_one_turn`, `queued_human_message_is_queued_item`, `task_notification_is_context_not_prompt`, `reminders_and_hooks_collapse_into_one_context`, `bash_exit_code_from_error_text` (`Exit code 2` → `Some(2)`), `bash_success_is_exit_zero`, `edit_counts_added_and_removed`, `write_create_counts_all_lines_added`, `slash_command_prompt_shows_as_command`, `subagent_runs_read_meta_json`, `search_texts_has_prompts_and_replies_only`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** `cargo test -p ezzio-core` → pass.
- [ ] **Step 5: UI:** cards as in the mockup ("You", "Sent while Claude was working" chip, "Added context · N system reminders, M hook output (hidden)" as `<details>`, "Ran command · exit N", "Edited file +A −R", "N sub-agent runs · types · Open panel", "Claude · final reply"). The panel lists runs and opens one with the same renderer. "Show all N turns" expands. Prove with a real session in the running app.
- [ ] **Step 6: Commit** `feat: clean transcripts and sub-agent panel`.

### Task 6: Fuzzy search (Ctrl+K)

**Files:**
- Modify: `index.rs`, `scan.rs` (write `search_texts` + title into `search`), `tests/index.rs`; app command `search(q, group_id)`; `Header.tsx`, `SessionList.tsx`

**Interfaces:**
- Produces: `pub fn fts_query(q: &str) -> Option<String>` (lowercase; split on whitespace; each term of ≥ 3 chars → its trigrams, de-duplicated, each wrapped in double quotes with inner quotes doubled; joined with ` OR `; None if no term has 3 chars); `Index::search(&self, q: &str, group_id: Option<i64>, limit: u32) -> Result<Vec<SearchHit>, CoreError>`; `pub struct SearchHit { pub session_id: String, pub kind: String, pub snippet: String }` ranked by `bm25`, one hit per session; terms under 3 chars fall back to a `LIKE` prefix match on titles and names. Hidden sessions are excluded; archived and prompts-only are included.

- [ ] **Step 1: Failing tests:** `fts_query_makes_quoted_trigrams` (`"migraton"` → `"mig" OR "igr" OR "gra" OR "rat" OR "ato" OR "ton"`), `typo_finds_session` (index "database migration" and "weather report"; `migraton` → the migration session first), `search_with_fts_syntax_does_not_error` (`a"b* -c AND (d:`), `reindex_replaces_search_rows` (index a file twice → one set of rows), `search_text_capped_at_200kb`, `search_finds_prompts_only_sessions`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** `cargo test -p ezzio-core` → pass.
- [ ] **Step 5: UI:** Ctrl+K focuses search; typing (150 ms debounce) replaces the list with "Results for “…”" rows (title + snippet); Esc clears; the selected group filters results. Prove in the running app with a typo.
- [ ] **Step 6: Commit** `feat: fuzzy search across sessions`.

### Task 7: Organising: rename, groups, archive, pin, hide

**Files:**
- Create: `crates/ezzio-core/src/organize.rs` (a second `impl Index`), `tests/organize.rs`
- Create: `app/src/hub/GroupPicker.tsx`, `SelectionBar.tsx`; Modify: `Sidebar.tsx`, `Detail.tsx`, `SessionList.tsx`, app commands

**Interfaces:**
- Produces on `Index`: `rename(id: &str, name: Option<&str>)` (also rewrites that session's `name` search row), `set_archived(ids: &[String], on: bool)`, `set_pinned(id: &str, on: bool)`, `set_hidden(ids: &[String], on: bool)`, `create_group(name: &str, color: &str) -> Result<i64, _>` (names unique, case-insensitive), `rename_group(id, name)`, `delete_group(id)` (members unlinked, sessions kept), `add_to_group(group: i64, ids: &[String])` (idempotent), `remove_from_group(group, ids)`, `groups() -> Vec<Group { id, name, color, count }>`, `meta() -> HashMap<String, SessionMeta { name, archived, pinned, hidden, group_ids }>`.
- Group colours: `#E8964A`, `#5B8DEF`, `#4CC38A`, `#C084FC`, `#F472B6`, `#FACC15`.
- App: `copy_resume_command(id) -> String` = `cd '<cwd>' && claude --resume <id>`, with `CLAUDE_CONFIG_DIR='<dir>' ` in front when the dir is not `~/.claude` (`/resume` lists by folder, see `docs/notes.md`). Opening an unread session marks it read.

- [ ] **Step 1: Failing tests:** `rename_is_searchable_and_clearable`, `group_names_unique_ignoring_case`, `session_in_two_groups_counts_in_both`, `delete_group_keeps_sessions`, `add_to_group_is_idempotent`, `archived_and_hidden_flags_round_trip`, `prompts_only_excludes_hidden_ids` (extends Task 4's test), `hidden_sessions_not_in_search`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** `cargo test -p ezzio-core` → pass.
- [ ] **Step 5: UI:** Rename inline with Save/Cancel and the hint "Saved in Ezzio and searchable. The AI title stays as a second line." (AI title as second line); "+ Add to group" picker (existing groups + new name and colour); sidebar groups with counts as filters; drag a row onto a group; Ctrl/Shift-click multi-select shows a selection bar (Add to group, Archive, Delete…); Archive/Unarchive; Pin/Unpin; Hidden filter with Unhide; Mark read; Copy command. Prove each in the running app.
- [ ] **Step 6: Commit** `feat: rename, groups, archive, pin and hide`.

### Task 8: Delete to the right trash

**Files:**
- Create: `crates/ezzio-core/src/trash.rs`, `tests/trash.rs`; Modify: `Cargo.toml` (`trash`, `urlencoding`), app command `delete_sessions(ids) -> DeleteReport`, `app/src/hub/DeleteDialog.tsx`

**Interfaces:**
- Produces:
  - `pub fn wsl_trash_home(unc: &Path) -> Option<(PathBuf, String)>`: for `\\wsl.localhost\<d>\home\<u>\…` (or `\\wsl$\…`) returns (UNC of `/home/<u>`, Linux path of the file); `/root/…` → `/root`; any other location → None.
  - `pub fn freedesktop_trash(file: &Path, home: &Path, linux_path: &str, now: DateTime<Utc>) -> Result<PathBuf, CoreError>`: creates `home/.local/share/Trash/{files,info}` if missing, picks a free name (`name`, `name.2`, …), writes `info/<name>.trashinfo` (`[Trash Info]`, `Path=` URL-encoded Linux path, `DeletionDate=YYYY-MM-DDTHH:MM:SS` local time), then renames the file into `files/`.
  - `pub enum TrashedTo { LinuxTrash { distro: String }, RecycleBin, AlreadyGone }`; `pub fn move_to_trash(path: &Path, now) -> Result<TrashedTo, CoreError>` (WSL path → `freedesktop_trash`; WSL path outside a home → error "Can't move this file to a trash; use Hide from Ezzio only"; native path → `trash::delete`; missing file → `AlreadyGone`).
  - `Index::forget(ids: &[String], archive_root: &Path)`: deletes rows, search rows and archived copies; sets hidden so history prompts stay hidden.
  - App `delete_sessions` refuses any id whose status is Running (`DeleteReport { deleted: Vec<String>, refused_running: Vec<String>, failed: Vec<(String, String)> }`).
- Dialog copy: title `Delete “<title>”?` (or `Delete N sessions?`); body for WSL: "Moves the transcript to the Linux trash in <distro> (~/.local/share/Trash) and removes it from Ezzio. You can restore it from there."; for Windows: "Moves the transcript to the Recycle Bin and removes it from Ezzio. You can restore it from the Recycle Bin."; buttons Cancel, Hide from Ezzio only, Delete; footnote "Running sessions can't be deleted."

- [ ] **Step 1: Failing tests:** `wsl_trash_home_parses_home_and_root`, `wsl_trash_home_none_outside_home`, `freedesktop_trash_writes_info_and_moves_file` (temp dir as home; `.trashinfo` has `Path=/home/u/.claude/projects/p/a%20b.jsonl`), `freedesktop_trash_picks_free_name`, `delete_missing_file_still_removes_from_ezzio`, `forget_removes_archive_copy_and_search_rows`, `delete_refuses_running` (core helper `deletable(status) -> bool`).
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** `cargo test -p ezzio-core` → pass.
- [ ] **Step 5: Running app:** delete a throwaway headless session; the file appears in `~/.local/share/Trash/files` with its `.trashinfo`, and the row is gone; a Running session's Delete is refused with the footnote. Multi-select delete of two test sessions works.
- [ ] **Step 6: Commit** `feat: delete sessions to the Linux trash or Recycle Bin`.
