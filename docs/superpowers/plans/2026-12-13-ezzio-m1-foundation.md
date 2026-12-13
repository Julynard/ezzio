# Ezzio M1: Foundation and done alerts. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Windows tray app that lists Claude Code sessions from WSL and shows a numbered unread count plus a Windows notification when a session finishes normally.

**Architecture:** A Cargo workspace with a pure-Rust core crate (`ezzio-core`: discovery, parsing, hook install, events, unread store), tested on Linux in WSL, and a Tauri 2 app (`app/`) that wraps the core with a tray, notifications and a small React UI, built on Windows. A Stop hook in WSL appends one JSON line per stop to `<config>/ezzio/events.jsonl`; the app polls that file through `\\wsl.localhost`.

**Tech Stack:** Rust (stable, MSVC on Windows), Tauri 2 (`tray-icon` feature, `tauri-plugin-notification`), `serde`/`serde_json`, `chrono`, `rusqlite` (bundled), `thiserror`; Vite + React + TypeScript; npm.

**Spec:** `docs/superpowers/specs/2026-12-13-ezzio-design.md`

## Milestones (one plan each; this file is M1)

| | Milestone | Spec sections |
|---|---|---|
| **M1** | Foundation and done alerts (this plan) | 3, 5.3, 6, 8 (core parts) |
| M2 | Session hub: index and search, clean transcripts, transcript archive, rename/groups/archive/delete, deleted-session prompts | 5.1, 5.4, 5.5, 5.9 |
| M3 | Built-in terminal: PTY tabs, quick commands, find bar, image paste, status line capture, usage panel, skill banner, full tray popover | 5.2, 5.8 (v1), 5.11 banner |
| M4 | Setup and accounts: first-run wizard, storage, add account, resume as, native Windows hook, installer and updater | 5.7, 7 |
| M5 | Files, photos and links (with OCR), Skills tab, Projects and git | 5.6, 5.10, 5.11, 5.12, 5.13 |
| M6 | Phone companion: home-screen web app over home Wi-Fi, QR pairing | 5.15 |
| v2 | Plan estimates, Office view (postponed), macOS/Linux | 5.8 (v2), 5.14 |

## Global Constraints

- Tauri 2. Licence MIT; keep third-party notices in `THIRD_PARTY_NOTICES.md`.
- Ezzio never sends session content anywhere and makes no network calls in M1.
- Ezzio never writes to Claude Code session files (`projects/**/*.jsonl`).
- Hooks print nothing to stdout and always exit 0, so they add no tokens and never block Claude Code.
- `settings.json` is changed only after showing the exact change, and only after writing a backup next to it.
- Done alerts only for a normal finish; interrupted or errored stops raise no alert.
- UI text uses percentages, never raw token counts (no usage UI in M1).
- Respect the OS reduced-motion setting for any animation.
- Brand: ink `#16181D`, light `#E6E8EC`, ding orange `#E8964A`; icons from `assets/brand/`.
- The repo is public: no real session data, names or paths of the author's work in fixtures or tests.

## Review Focus

1. **A session file still being written** (last line cut off mid-JSON): parsing skips that line and returns the rest. Test: Task 2 `partial_last_line_is_skipped`.
2. **WSL stopped, or a distro path that doesn't exist:** discovery returns an empty list within the timeout instead of hanging. Test: Task 3 `missing_root_returns_empty_fast`.
3. **`settings.json` that is invalid JSON, or already has other hooks:** install refuses invalid JSON without writing anything, keeps every existing hook and key, and never adds Ezzio's hook twice. Tests: Task 4 `invalid_json_refused`, `keeps_existing_hooks`, `install_is_idempotent`.
4. **`events.jsonl` truncated or replaced** (size smaller than the saved offset): the reader starts again from 0 without crashing. Test: Task 5 `truncated_file_resets_offset`.
5. **Several stops for the same session before you look:** one unread entry per session, moved to the latest time; numbering stays 1..n. Test: Task 5 `repeat_stop_keeps_one_entry`.

---

### Task 0: Toolchain and workspace skeleton

**Files:**
- Create: `Cargo.toml` (workspace: members `crates/ezzio-core`, `app/src-tauri`)
- Create: `crates/ezzio-core/Cargo.toml`, `crates/ezzio-core/src/lib.rs`
- Create: `scripts/win-sync.ps1`
- Modify: `.gitignore` (add `target/`, `app/node_modules/`, `app/dist/`; `node_modules/`, `dist/`, `target` already present)

**Interfaces:**
- Produces: crate `ezzio_core` (edition 2021) with modules declared in later tasks.

- [ ] **Step 1: Install Rust in WSL (no admin):** `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`, then `source ~/.cargo/env`. Verify: `cargo --version` prints a version.
- [ ] **Step 2: Windows toolchain (the author runs these; needs admin for step b):**
  a. Install Rust with `rustup-init.exe` (default MSVC host).
  b. Install "Visual Studio Build Tools 2022" with the workload "Desktop development with C++" (includes the Windows SDK).
  c. WebView2 is built into Windows 11; on Windows 10 install the Evergreen runtime.
  Verify in PowerShell: `cargo --version` and `rustc -vV` shows `host: x86_64-pc-windows-msvc`.
- [ ] **Step 3: Create the workspace files** listed above; `lib.rs` is empty except module declarations added by later tasks.
- [ ] **Step 4: Write `scripts/win-sync.ps1`:** mirrors the WSL repo to `C:\dev\ezzio` with `robocopy \\wsl.localhost\Ubuntu\home\<user>\personal\ezzio C:\dev\ezzio /MIR /XD target node_modules dist .git`. The WSL user name is a parameter (`-WslUser`) with no default, so no personal path is committed. Windows builds always run from `C:\dev\ezzio`, never from the `\\wsl.localhost` path (slow, and file watching fails there).
- [ ] **Step 5: Verify:** `cargo test -p ezzio-core` in WSL passes with 0 tests.
- [ ] **Step 6: Commit:** `chore: add cargo workspace and windows sync script`

### Task 1: Spike: what the Stop hook receives

Records facts later tasks depend on; produces notes, not product code.

**Files:**
- Modify: `docs/notes.md` (new section "Spike: Stop hook input")

- [ ] **Step 1:** Temporarily add to the author's `~/.claude/settings.json` (backup first) a `Stop` hook running `bash -c 'cat >> /tmp/ezzio-stop-spike.jsonl; echo >> /tmp/ezzio-stop-spike.jsonl'`.
- [ ] **Step 2:** In a new Claude Code session: (a) let one prompt finish; (b) press Esc to interrupt a second prompt mid-answer; (c) run a prompt that spawns a sub-agent.
- [ ] **Step 3:** Record in `docs/notes.md`: every field name in the hook input; whether Stop fires on interrupt; whether sub-agent stops arrive as `Stop` or `SubagentStop`; for each case, the last assistant record's `message.stop_reason` and any last user record text in the transcript. Copy field names only, no prompt text.
- [ ] **Step 4:** Remove the spike hook (restore the backup). Verify `diff` with the backup is empty.
- [ ] **Step 5: Commit:** `docs: record stop hook spike results`

If the results contradict Task 5's `classify_stop` rules, update those rules and their tests before implementing Task 5.

### Task 2: Session summary parser

**Files:**
- Create: `crates/ezzio-core/src/session.rs`
- Create: `crates/ezzio-core/tests/session.rs`
- Create: `crates/ezzio-core/tests/fixtures/sessions/*.jsonl` (hand-written, made-up content)

**Interfaces:**
- Produces:
  - `pub struct UsageTotals { pub input: u64, pub output: u64, pub cache_creation: u64, pub cache_read: u64 }` (`Default`, `PartialEq`, `Debug`, `Serialize`)
  - `pub struct SessionSummary { pub id: String, pub project_dir: String, pub cwd: Option<String>, pub title: String, pub title_is_ai: bool, pub org_ids: Vec<String>, pub started_at: Option<DateTime<Utc>>, pub last_activity: Option<DateTime<Utc>>, pub prompts: u32, pub last_stop_reason: Option<String>, pub usage: UsageTotals, pub subagent_usage: UsageTotals }` (`Serialize`, `Debug`, `Clone`)
  - `pub fn parse_session(path: &Path) -> Result<SessionSummary, CoreError>`
  - `pub enum CoreError` (thiserror) in `crates/ezzio-core/src/error.rs` with at least `Io(std::io::Error)`, `Json(serde_json::Error)`, `NotASession`.

Rules (from the spec and the record formats checked on 2026-12-13):
- `id` = file stem; `project_dir` = parent folder name.
- Title: the last `{"type":"ai-title","aiTitle":…}` wins (`title_is_ai = true`); otherwise the first user prompt's text, whitespace collapsed, cut to 60 characters with `…`; otherwise `"Untitled session"`.
- `org_ids`: `organizationUuid` from every `{"type":"session-owner"}` record, in first-seen order, no duplicates.
- `prompts`: user records with `isSidechain` false whose `message.content` is a string or contains a `text` block (tool results don't count).
- Usage: for assistant records, group by `message.id`; the **last** row of each id is that message's usage (streamed turns repeat rows with growing `output_tokens`). Records with `isSidechain: true` go to `subagent_usage`, the rest to `usage`.
- `last_stop_reason`: `message.stop_reason` of the last non-sidechain assistant record.
- Unparsable lines are skipped; a file with no user or assistant record is `NotASession`.

- [ ] **Step 1: Write the failing tests** in `tests/session.rs`:
  - `ai_title_last_wins`: fixture with two `ai-title` records "First" then "Second" → `title == "Second"`, `title_is_ai`.
  - `title_falls_back_to_first_prompt`: no ai-title, first prompt `"  fix   the\nlogin page please and also check the session timeout handling today"` → `title == "fix the login page please and also check the session timeo…"` (60 chars incl. `…`), `!title_is_ai`.
  - `two_orgs_in_order`: owner records org `"org-a"`, `"org-b"`, `"org-a"` → `org_ids == ["org-a","org-b"]`.
  - `streamed_usage_counted_once`: two rows id `msg_1` with output 10 then 50, one row `msg_2` output 5 → `usage.output == 55`.
  - `sidechain_usage_separate`: sidechain assistant row output 7 → `subagent_usage.output == 7`, not in `usage`.
  - `tool_results_not_prompts`: 2 text prompts + 1 tool_result user record → `prompts == 2`.
  - `partial_last_line_is_skipped`: valid file whose last line is `{"type":"assistant","mess` → parses, `prompts` as before.
  - `no_messages_is_not_a_session`: file with only an `ai-title` record → `Err(CoreError::NotASession)`.
- [ ] **Step 2: Run** `cargo test -p ezzio-core --test session`. Expected: compile errors / FAIL (missing module).
- [ ] **Step 3: Implement** `parse_session` in `session.rs`: stream the file line by line with `BufReader`, `serde_json::Value` per line.
- [ ] **Step 4: Run** the same command. Expected: 8 passed.
- [ ] **Step 5: Commit:** `feat(core): parse session summaries`

### Task 3: Discovering Claude Code folders and sessions

**Files:**
- Create: `crates/ezzio-core/src/sources.rs`
- Create: `crates/ezzio-core/tests/sources.rs`

**Interfaces:**
- Consumes: `parse_session` (Task 2).
- Produces:
  - `pub struct ConfigDir { pub path: PathBuf, pub label: String }` (`label` e.g. `"WSL Ubuntu ~/.claude"`)
  - `pub fn parse_wsl_list(raw: &[u8]) -> Vec<String>`: output of `wsl.exe -l -q` is UTF-16LE, may start with a BOM and contain NULs and blank lines; returns distro names, trimmed, non-empty.
  - `pub fn wsl_candidate_roots(distros: &[String], users_by_distro: &HashMap<String, String>) -> Vec<PathBuf>`: `\\wsl.localhost\<distro>\home\<user>\.claude`.
  - `pub fn find_config_dirs(roots: &[PathBuf], timeout: Duration) -> Vec<ConfigDir>`: keeps roots that contain a `projects` folder; each root checked on its own thread and abandoned after `timeout`.
  - `pub fn list_session_files(dir: &ConfigDir) -> Vec<PathBuf>`: `projects/*/*.jsonl`, newest modified first.
- In the app (Task 6), users per distro come from `wsl.exe -d <distro> -- sh -c 'echo $HOME'`; that call is not in the core.

- [ ] **Step 1: Write the failing tests:**
  - `parses_utf16_list`: bytes of UTF-16LE `"\u{feff}Ubuntu\r\nDebian\r\n\r\n"` → `["Ubuntu","Debian"]`.
  - `candidate_root_path`: `("Ubuntu","dev")` → `\\wsl.localhost\Ubuntu\home\dev\.claude` (compare via `PathBuf::from` string).
  - `finds_dirs_with_projects`: temp dir with `a/projects/` and `b/` → only `a`.
  - `missing_root_returns_empty_fast`: root `/definitely/not/here`, timeout 2 s → empty, elapsed < 2.5 s.
  - `sessions_newest_first`: two `.jsonl` files with set mtimes → newer first; non-jsonl files ignored.
- [ ] **Step 2: Run** `cargo test -p ezzio-core --test sources`. Expected: FAIL.
- [ ] **Step 3: Implement** in `sources.rs` (`std::thread` + `mpsc::recv_timeout` for the timeout; `filetime` dev-dependency for the mtime test).
- [ ] **Step 4: Run** the same command. Expected: 5 passed.
- [ ] **Step 5: Commit:** `feat(core): discover claude code folders and sessions`

### Task 4: Stop hook script and settings installer

**Files:**
- Create: `hook/ezzio-stop-hook.sh`
- Create: `crates/ezzio-core/src/hooks.rs`
- Create: `crates/ezzio-core/tests/hooks.rs`, `crates/ezzio-core/tests/fixtures/settings/*.json`

**Interfaces:**
- Produces:
  - Script contract: reads the hook JSON on stdin, appends exactly one line `{"ts":"<UTC RFC3339>","event":<stdin JSON with newlines removed>}` to `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/ezzio/events.jsonl` (creating the folder), prints nothing, exits 0 even on error. POSIX `sh`, no `jq`.
  - `pub const HOOK_MARKER: &str = "ezzio-stop-hook.sh";`
  - `pub struct InstallPlan { pub settings_path: PathBuf, pub before: String, pub after: String, pub already_installed: bool }`
  - `pub fn plan_install(settings_path: &Path, hook_command: &str) -> Result<InstallPlan, CoreError>`: adds `{"hooks":[{"type":"command","command":<hook_command>}]}` to `hooks.Stop`, creating `hooks`/`Stop` if absent; missing file = `{}`.
  - `pub fn plan_uninstall(settings_path: &Path) -> Result<InstallPlan, CoreError>`: removes only entries whose command contains `HOOK_MARKER`; drops a now-empty `Stop` array.
  - `pub fn apply(plan: &InstallPlan, now: DateTime<Utc>) -> Result<PathBuf, CoreError>`: writes the backup `settings.json.ezzio-backup-<YYYYMMDDTHHMMSSZ>`, then writes `after` (pretty JSON, 2 spaces); returns the backup path; refuses (`CoreError::Changed`) if the file no longer equals `before`.
  - Add `CoreError::InvalidSettings(String)` and `CoreError::Changed`.
  - Hook command written to settings: `sh "<config dir>/ezzio/ezzio-stop-hook.sh"`; the app copies the script there (Task 6).

- [ ] **Step 1: Write the failing tests:**
  - `adds_stop_hook_to_empty`: `{}` → `after` has `hooks.Stop[0].hooks[0].command == cmd`.
  - `keeps_existing_hooks`: fixture shaped like a real file with `SessionStart` and `UserPromptSubmit` hooks plus `statusLine` and `enabledPlugins` → all present and unchanged in `after`.
  - `install_is_idempotent`: plan on a file that already has the hook → `already_installed`, `after == before`.
  - `invalid_json_refused`: `{ "hooks": ` → `Err(InvalidSettings)`, file untouched.
  - `uninstall_removes_only_ours`: file with ours plus another Stop hook → other remains.
  - `apply_writes_backup_first`: backup file content equals `before`; settings content equals `after`.
  - `apply_refuses_if_changed`: modify the file after planning → `Err(Changed)`, file keeps the modified content.
  - `script_appends_one_line` (`#[cfg(unix)]`): run `sh hook/ezzio-stop-hook.sh` with `CLAUDE_CONFIG_DIR` = temp dir and a two-line JSON on stdin → `events.jsonl` has 1 line, parses as JSON, `event.session_id` matches; stdout empty; exit 0.
- [ ] **Step 2: Run** `cargo test -p ezzio-core --test hooks`. Expected: FAIL.
- [ ] **Step 3: Implement** the script and `hooks.rs` (`serde_json` with `preserve_order` so key order survives).
- [ ] **Step 4: Run** the same command. Expected: 8 passed.
- [ ] **Step 5: Commit:** `feat(core): stop hook script and safe settings installer`

### Task 5: Reading stop events, classifying stops, unread store

**Files:**
- Create: `crates/ezzio-core/src/events.rs`, `crates/ezzio-core/src/unread.rs`
- Create: `crates/ezzio-core/tests/events.rs`, `crates/ezzio-core/tests/unread.rs`

**Interfaces:**
- Consumes: hook line format (Task 4), `parse_session`-style reading (Task 2).
- Produces:
  - `pub struct StopEvent { pub ts: DateTime<Utc>, pub session_id: String, pub transcript_path: Option<String>, pub cwd: Option<String>, pub event_name: String }`
  - `pub fn read_new_events(path: &Path, offset: u64) -> Result<(Vec<StopEvent>, u64), CoreError>`: returns events after `offset` and the new offset; stops before an incomplete last line (no trailing `\n`); if file length < `offset`, starts from 0.
  - `pub enum StopKind { Done, Interrupted, Unknown }` (`Debug`, `PartialEq`, `Serialize`)
  - `pub fn classify_stop(transcript: &Path) -> StopKind`: last non-sidechain user/assistant record decides: a user record whose text starts with `"[Request interrupted by user"` → `Interrupted`; an assistant record with `stop_reason == "end_turn"` → `Done`; anything else → `Unknown`. (Adjust to Task 1's findings.)
  - `pub struct UnreadStore` (SQLite file via `rusqlite`, table `unread(session_id TEXT PRIMARY KEY, title TEXT, project TEXT, account_org TEXT, stopped_at TEXT)`):
    `open(path: &Path) -> Result<Self, CoreError>`, `mark_unread(&self, entry: &UnreadEntry) -> Result<(), CoreError>` (upsert, newer `stopped_at` wins), `mark_read(&self, session_id: &str)`, `clear_all(&self)`, `list(&self) -> Result<Vec<NumberedUnread>, CoreError>` oldest first, numbered from 1.
  - `pub struct UnreadEntry { pub session_id: String, pub title: String, pub project: String, pub account_org: Option<String>, pub stopped_at: DateTime<Utc> }`; `pub struct NumberedUnread { pub n: u32, pub entry: UnreadEntry }`.

- [ ] **Step 1: Write the failing tests:**
  - `reads_events_and_offset`: two lines → 2 events, offset = file length.
  - `waits_for_incomplete_line`: second line without `\n` → 1 event, offset at end of first line.
  - `truncated_file_resets_offset`: offset 10_000 on a 200-byte file → reads from 0.
  - `classify_done` / `classify_interrupted` / `classify_unknown_when_tool_use_last`: fixtures whose last records are, respectively, assistant `end_turn`; user `"[Request interrupted by user]"`; assistant `tool_use`.
  - `numbering_oldest_first`: mark A at 10:00, B at 10:05 → `[(1,A),(2,B)]`.
  - `repeat_stop_keeps_one_entry`: mark A at 10:00, B at 10:05, A at 10:10 → `[(1,B),(2,A)]`, 2 rows.
  - `mark_read_renumbers`: A, B, C then read B → `[(1,A),(2,C)]`.
- [ ] **Step 2: Run** `cargo test -p ezzio-core --test events --test unread`. Expected: FAIL.
- [ ] **Step 3: Implement** `events.rs` and `unread.rs`.
- [ ] **Step 4: Run** the same command. Expected: 9 passed.
- [ ] **Step 5: Commit:** `feat(core): stop events, stop classification, unread store`

### Task 6: Tauri app: tray, notifications, session list, Connect screen

**Files:**
- Create: `app/` via `npm create tauri-app@latest app -- --template react-ts --manager npm` (then trim the demo)
- Create: `app/src-tauri/src/lib.rs` (commands + setup), `app/src-tauri/src/tray.rs`, `app/src-tauri/src/watch.rs`
- Create: `app/src/App.tsx`, `app/src/api.ts`, `app/src/screens/Sessions.tsx`, `app/src/screens/Connect.tsx`, `app/src/styles.css`
- Create: `assets/brand/tray/badges/` (unread tray icons with counts), `scripts/render-tray-badges.py`
- Create: `THIRD_PARTY_NOTICES.md` (start the file; Tauri and crates are licence-compatible, list notable ones)
- Modify: `app/src-tauri/tauri.conf.json` (productName `Ezzio`, identifier `io.github.julynard.ezzio`, window 1100×720, `minimizeToTray` behaviour via close handler), `app/src-tauri/Cargo.toml` (depend on `ezzio-core`, `tauri` with `tray-icon`, `tauri-plugin-notification`)

**Interfaces:**
- Consumes: everything from Tasks 2–5.
- Produces (Tauri commands, used by the UI and by M2+):
  - `list_sessions() -> Vec<SessionRow>` where `SessionRow { id, title, project, cwd, last_activity, org_ids, unread_n: Option<u32> }`, newest first, at most 200.
  - `list_unread() -> Vec<NumberedUnread>`; `mark_read(session_id: String)`; `mark_all_read()`.
  - `connect_preview() -> Vec<InstallPlan>` (one per found config dir); `connect_apply(settings_paths: Vec<String>) -> Vec<String>` (backup paths). Apply also copies `hook/ezzio-stop-hook.sh` (bundled as a resource) to `<config>/ezzio/`.
  - Event to UI: `"unread-changed"` with the new `Vec<NumberedUnread>`.
- App data (unread DB) in Tauri's app data dir for M1; M4 moves it to the user-chosen data folder.

Behaviour:
- Startup: discover distros and users, `find_config_dirs` (timeout 3 s per root) on a background thread.
- `watch.rs`: every 1 s, for each config dir, `read_new_events` on `<dir>/ezzio/events.jsonl`; for each `Stop` event with `background_running == 0`: `classify_stop(transcript_path)`; only `Done` → summary title/project → `mark_unread` → tray update → notification. Offsets kept in memory and saved in the unread DB (table `offsets(path TEXT PRIMARY KEY, offset INTEGER)`), so a restart doesn't replay old events.
- Notification: title `Ezzio`, body `"<n> · <title> is done"`; clicking it shows the window on that session.
- Tray: idle icon `tray-idle-*-taskbar-32.png` when no unread; else the badge icon for the count (1–9, then `9+`), dark or light taskbar variant from the Windows theme. Left-click toggles the window; menu: Open Ezzio, Mark all read, Quit.
- Window close hides to tray; Quit exits (no running sessions to protect in M1).
- UI: Sessions screen (title, project, relative time, one small badge per org id showing its first 4 characters until M4 adds account names, unread number chip); unread list on top; Connect screen shows each `InstallPlan` as before/after text, an Apply button per config dir, the backup path after applying, and a Disconnect button that previews and applies `plan_uninstall`.
- `scripts/render-tray-badges.py` renders the count badges from `assets/brand/src/tray-unread-*-taskbar.svg` plus a `#E8964A` circle with the white count (16/20/24/32 px), using the logo skill's `render_png.py` or Chrome headless.

- [ ] **Step 1: Scaffold** the app and wire `ezzio-core` as a path dependency. Verify on Windows (after `win-sync.ps1`): `cd C:\dev\ezzio\app; npm install; npm run tauri dev` opens an empty Ezzio window.
- [ ] **Step 2: Write `src-tauri` unit test** `tray::badge_name`: `badge_name(0, Theme::Dark) == "tray-idle-dark-taskbar-32.png"`, `badge_name(3, Theme::Light) == "tray-unread-light-3-32.png"`, `badge_name(12, Theme::Dark) == "tray-unread-dark-9plus-32.png"`. Run `cargo test` for the `src-tauri` package (name it `ezzio-app` in its `Cargo.toml`) in WSL (needs Linux Tauri deps; if missing, run on Windows). Expected: FAIL, then implement `badge_name(count: u32, theme: Theme) -> String`, then PASS.
- [ ] **Step 3: Implement** commands, watcher, tray, notification, UI screens as described above.
- [ ] **Step 4: Verify in the running app (Windows):**
  1. Connect screen lists `WSL Ubuntu ~/.claude`; Apply writes a backup and adds the hook; `settings.json` diff shows only the new Stop entry.
  2. In WSL, run `claude`, send "say hi", wait for the answer → within 2 s the tray shows **1** and a notification "1 · <title> is done".
  3. Start another prompt and press Esc mid-answer → no new notification.
  4. Click the notification → window opens on that session; it shows as read; tray returns to idle.
  5. Close the window → app stays in the tray; Quit from the tray menu exits.
  6. Disconnect → preview shows only Ezzio's entry removed; after applying, a finished session raises no alert.
  Save screenshots of steps 2 and 4 under `docs/proof/m1/` (made-up prompts only).
- [ ] **Step 5: Commit:** `feat(app): tray, done notifications, session list, connect screen`

### Task 7: Spikes that shape M3 and M4

**Files:**
- Modify: `docs/notes.md` (sections "Spike: shared projects folder", "Spike: status line limits")

- [ ] **Step 1: Shared projects folder.** Create `~/.claude-spike` with `ln -s ~/.claude/projects ~/.claude-spike/projects`, log in there with a second account (`CLAUDE_CONFIG_DIR=~/.claude-spike claude`, `/login`), and try `claude --resume <id of a session made with the first account>`. Record: does resume find it; does it append to the same file; does the first account still resume it afterwards; any errors. Then remove `~/.claude-spike` (the symlink only; never `rm -r` the target).
- [ ] **Step 2: Status line limits.** Temporarily point `statusLine.command` at a script that saves stdin to `/tmp/ezzio-statusline.json` and then runs the existing status line command. Record which `rate_limits` fields exist (including any reset time), and how `context_window` looks. Restore the setting from its backup.
- [ ] **Step 3:** Update spec §11.1 and §11.3 with the outcomes (one line each) and commit: `docs: record shared-folder and status line spikes`
