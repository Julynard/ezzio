# Ezzio M3a: Built-in terminal. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ezzio runs the real Claude Code CLI in its own tabs: open or resume any session from the hub, start a new one, type quick commands, find text, and paste screenshots. Closing the window never stops a session.

**Architecture:** The Rust app owns one ConPTY per tab (`portable-pty`), started as `wsl.exe -d <distro> --cd <folder> -- bash -lic 'exec [env CLAUDE_CONFIG_DIR=…] claude …'` (see `docs/notes.md`, "Spike: pseudo-terminal into WSL"). Output goes to the window as batched events; xterm.js draws it and answers terminal queries. Command building, path conversion, command lists and pasted-image storage are pure core functions with tests.

**Tech Stack:** as M2, plus `portable-pty` 0.9 (app), `sha2` (core), `@xterm/xterm` 6, `@xterm/addon-fit`, `@xterm/addon-search`.

**Spec:** `docs/superpowers/specs/2026-12-13-ezzio-design.md` §5.2 (tabs, quick commands, find bar, image paste, transcript tab), §5.3 (read once viewed), §7 steps 6–9 and 11, anti-goal "killing running sessions because the window was closed". M3b covers status line capture, status bar, usage panel, skill banner and the tray popover; M5 covers the session-files sidebar.

## Global Constraints

- Closing the window minimizes; sessions keep running. Quit (tray) asks first while any tab's process is alive. Closing a tab whose process is alive asks first.
- Ezzio writes to a terminal only what the user typed, clicked (quick commands) or pasted.
- No network calls; no tokens spent by Ezzio itself.
- UI copy and look follow `docs/design/mockup/Terminal.dc.html` and §9; no dead buttons (Files, usage panel, skill banner wait for M3b/M5 and are hidden).
- Fixtures and tests use made-up paths and names; the repo is public.
- Work on `main`; ask before every push.

## Review Focus

1. **A tab's process exits** (`/exit`, Ctrl+D, crash, WSL stops): the tab shows "Exited (code N)" with "Resume" (when the session id is known) and "Close"; no process or thread is left behind. Test: Task 2 `exited_tab_reports_code`.
2. **Very fast output** (a large diff, `cat` of a big file): the window stays responsive; output is batched (at most one event per tab every 16 ms). Test: Task 2 `output_is_batched`.
3. **Window resize while Claude draws:** the PTY gets the new size once per settle (debounced 100 ms), so the screen redraws without garbage. Covered in Task 3's running-app step.
4. **Folder or flags with spaces, quotes, `$`, backticks or non-ASCII:** quoted so the shell runs exactly that folder and those flags. Test: Task 1 `quotes_hostile_folder_and_flags`.
5. **Opening the same session twice:** focuses the existing tab instead of a second `claude --resume` on one transcript. Test: Task 3 `open_same_session_focuses_existing_tab`.

---

### Task 1: Launch commands and path conversion (core)

**Files:**
- Create: `crates/ezzio-core/src/launch.rs`, `crates/ezzio-core/tests/launch.rs`

**Interfaces:**
- Produces:
  - `pub struct LaunchSpec { pub config_dir: String, pub cwd: Option<String>, pub resume: Option<String>, pub extra_flags: Vec<String> }` (`config_dir` and `cwd` as Ezzio stores them: config dir as a Windows path, cwd as the session's own path, Linux for WSL)
  - `pub struct Launch { pub program: String, pub args: Vec<String>, pub cwd: Option<String> }` (`cwd` set only for native Windows)
  - `pub fn launch_command(spec: &LaunchSpec) -> Result<Launch, CoreError>`:
    - WSL config dir (`\\wsl.localhost\<d>\…` or `\\wsl$\<d>\…`): program `wsl.exe`, args `["-d", d, "--cd", cwd_or_"~", "--", "bash", "-lic", script]`, where script = `exec ` + optional `env CLAUDE_CONFIG_DIR='<linux dir>' ` (only when the dir is not `/home/<u>/.claude` or `/root/.claude`) + `claude` + ` --resume <id>` + each extra flag single-quoted.
    - Native Windows dir: program `claude`, args `["--resume", id, flags…]`, `cwd` = the session's folder; `CLAUDE_CONFIG_DIR` handled by the app as an env var when not `%USERPROFILE%\.claude`.
    - A resume id must match `[A-Za-z0-9-]+`, else `CoreError::Invalid`.
  - `pub fn to_wsl_path(windows_path: &str) -> Option<String>`: `C:\Users\x\a b.png` → `/mnt/c/Users/x/a b.png`; a `\\wsl…` path → its Linux path; anything else → None.
  - `pub fn shell_quote(s: &str) -> String` (POSIX single quotes; `'` → `'\''`).

- [ ] **Step 1: Failing tests:** `default_wsl_dir_has_no_env`, `other_wsl_dir_sets_config_env`, `resume_adds_flag`, `quotes_hostile_folder_and_flags` (cwd `/home/dev/it's $HOME \`x\` café`, flag `--append-system-prompt=a b`), `rejects_bad_resume_id` (`abc; rm -rf ~`), `native_windows_runs_claude_in_folder`, `no_cwd_starts_in_home`, `wsl_path_from_drive_and_unc`.
- [ ] **Step 2:** `cargo test -p ezzio-core` → FAIL. **Step 3:** Implement. **Step 4:** → PASS.
- [ ] **Step 5: Commit** `feat(core): launch commands for terminal tabs`.

### Task 2: PTY manager in the app

**Files:**
- Create: `app/src-tauri/src/pty.rs`, `app/src-tauri/src/batch.rs` (pure, unit-tested with `#[cfg(test)]` in the app crate, run on Windows)
- Modify: `app/src-tauri/Cargo.toml` (`portable-pty = "0.9"`), `lib.rs` (commands, state, Quit), `tray.rs` (Quit asks)

**Interfaces:**
- Produces (Tauri commands): `open_tab(target: TabTarget, cols: u16, rows: u16) -> Result<TabInfo, String>` with `TabTarget = Resume { session_id } | New { config_dir: String, cwd: Option<String> }`; `write_tab(id: u32, data: String)`; `resize_tab(id: u32, cols: u16, rows: u16)`; `close_tab(id: u32)` (kills the process tree; the window asks first); `list_tabs() -> Vec<TabInfo>`; `running_tabs() -> u32`.
- `TabInfo { id: u32, session_id: Option<String>, title: String, cwd: Option<String>, config_dir: String, alive: bool, exit_code: Option<u32> }`.
- Events: `pty-output` `{ id, data }` (UTF-8 text, split only on character boundaries), `pty-exit` `{ id, code }`, `quit-requested` (tray Quit while tabs are alive).
- `batch.rs`: `pub struct Batcher { … }` with `push(&mut self, bytes: &[u8]) -> Option<String>` returning text only when ≥ 16 ms passed since the last flush or ≥ 64 KB is waiting, and `flush(&mut self) -> Option<String>`; keeps an incomplete UTF-8 tail for the next push.
- A new tab's session id: for Resume it is known; for New, the newest session file created in that config dir's project folder after the tab started is taken as its id (polled by the scanner), so the tab title and read state follow it.
- `quit_app()` command: kills every tab, then exits (the window calls it after the user confirms).

- [ ] **Step 1: Failing tests** (app crate, `cargo test -p ezzio-app` on Windows): `output_is_batched` (three pushes within 16 ms → one flush), `utf8_split_is_kept_for_next_push` (`é` split across pushes), `big_output_flushes_at_64kb`, `exited_tab_reports_code` (spawn `cmd /c exit 3` through the manager → `pty-exit` with 3, `alive == false`, reader thread ended).
- [ ] **Step 2:** FAIL. **Step 3:** Implement: one reader thread per tab feeding a `Batcher`, a waiter thread for the exit code; `Drop` kills the child. Tray Quit: if `running_tabs() > 0`, show the window and emit `quit-requested`; else exit.
- [ ] **Step 4:** PASS. **Step 5: Commit** `feat(app): pseudo-terminal tabs`.

### Task 3: Terminal tabs in the window

**Files:**
- Modify: `app/package.json` (`@xterm/xterm`, `@xterm/addon-fit`, `@xterm/addon-search`), `app/src/App.tsx`, `app/src/shell/Header.tsx`, `app/src/hub/Detail.tsx`
- Create: `app/src/term/tabs.ts` + `tabs.test.ts` (pure tab model), `app/src/term/TerminalView.tsx`, `app/src/term/NewSession.tsx`, `app/src/term/QuitDialog.tsx`

**Interfaces:**
- `tabs.ts`: `type Tab = { id: number; sessionId: string | null; title: string; alive: boolean; exitCode: number | null }`; `openOrFocus(tabs, active, target) -> { tabs, active, toOpen: boolean }` (a Resume of a session already open focuses it); `closeTab(tabs, active, id) -> { tabs, active }` (active moves to the right neighbour, else left, else hub); `markExited(tabs, id, code)`.
- Header: Sessions tab, then one tab per terminal (dot: green alive, grey exited; × close), then "+ New session".
- Detail actions: "Open in Ezzio terminal" (live sessions only).
- New session dialog: recent folders from the index (most recent first, 10), "Other folder…" text field, config folder picker (discovered dirs, default first); Start.
- Terminal view header per mockup: title, Terminal | Transcript sub-tabs (Transcript = the hub's `TranscriptPane`). Exited tab: banner "Claude Code exited (code N)" with Resume and Close.
- Viewing a tab marks its session read (§5.3).

- [ ] **Step 1: Failing tests** (vitest): `open_same_session_focuses_existing_tab`, `new_session_always_opens`, `close_moves_to_right_neighbour_then_left_then_hub`, `exited_tab_keeps_its_place`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement; xterm options: `allowProposedApi`, scrollback 10 000, font JetBrains Mono 13 px, theme from §9 colours; fit on resize (debounced 100 ms) → `resize_tab`; `onData` → `write_tab`.
- [ ] **Step 4:** PASS; `npm run build` clean.
- [ ] **Step 5: Running app (with the author's OK to bring the window up):** resume a session from the hub; start a new session in a folder; type a prompt; resize; `/exit` shows the exited banner; X then reopen keeps the tab alive; tray Quit with a live tab asks first.
- [ ] **Step 6: Commit** `feat(ui): terminal tabs`.

### Task 4: Quick commands and the command list (Ctrl+/)

**Files:**
- Create: `crates/ezzio-core/src/commands.rs`, `crates/ezzio-core/tests/commands.rs`, fixture `tests/fixtures/commands/` (a config dir with `commands/deploy.md` with frontmatter `description:` and `commands/git/sync.md`)
- Create: `app/src/term/QuickCommands.tsx`, `app/src/term/CommandPalette.tsx`; app command `list_commands(config_dir)`

**Interfaces:**
- `pub struct SlashCommand { pub name: String, pub description: String, pub source: String }` (`source` = `built-in` or `yours`); `pub fn list_commands(config_dir: &Path) -> Vec<SlashCommand>`: built-ins (`/usage`, `/compact`, `/context`, `/model`, `/clear`, `/rewind`, `/resume`, `/status`, `/cost`, `/memory`, `/agents`, `/help`, each with a one-line description) then `<config>/commands/**/*.md` as `/name` (sub-folder → `/folder:name`), description from frontmatter `description:` or the first non-empty line.
- Quick commands bar (mockup row): the six buttons and "All commands · Ctrl /". A button writes the command text only, without Enter (the user presses Enter), matching the mockup copy "types the command into the terminal".
- Palette: filter box, arrow keys, Enter types the chosen command.

- [ ] **Step 1: Failing tests:** `builtins_come_first`, `user_commands_read_from_md`, `subfolder_command_gets_prefix`, `description_from_frontmatter_or_first_line`, `missing_commands_folder_is_fine`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS.
- [ ] **Step 5: Commit** `feat: quick commands and command list`.

### Task 5: Find bar (Ctrl+Shift+F) with three scopes

**Files:**
- Create: `app/src/term/FindBar.tsx`, `app/src/term/find.ts` + `find.test.ts`

**Interfaces:**
- Scopes: **Terminal** (xterm search addon: next/previous, "n of m" from `onDidChangeResults`, highlights), **Whole session** (switches to the Transcript sub-tab and shows only turns with a match, matches marked), **All sessions** (puts the text in the hub search and switches to Sessions).
- `find.ts`: `turnsMatching(turns: Turn[], q: string): number[]` (indices of turns whose prompt or items contain `q`, case-insensitive; empty `q` → all); `highlight(text: string, q: string): { text: string; hit: boolean }[]`.
- Ctrl+Shift+F opens the bar (Ctrl+F stays with the CLI); Esc closes it and returns focus to the terminal.

- [ ] **Step 1: Failing tests:** `turns_matching_finds_prompt_reply_and_command`, `turns_matching_ignores_case`, `highlight_splits_all_hits`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS. Running app: each scope works on a real session.
- [ ] **Step 5: Commit** `feat(ui): find bar with terminal, session and all-sessions scopes`.

### Task 6: Image paste

**Files:**
- Create: `crates/ezzio-core/src/paste.rs`, `crates/ezzio-core/tests/paste.rs`; app command `save_pasted_image(tab_id, bytes: Vec<u8>, mime: String) -> String`; Modify `TerminalView.tsx`

**Interfaces:**
- `pub fn save_image(root: &Path, session: Option<&str>, bytes: &[u8], ext: &str) -> Result<PathBuf, CoreError>`: stores `<root>/attachments/<session or "unsorted">/<first 16 hex of sha256>.<ext>`, once per content; `ext` limited to `png`, `jpg`, `gif`, `webp`.
- Paste handler: when the clipboard has an image, prevent the default paste, save it, and type the path for the tab's side (`to_wsl_path` for WSL tabs, the Windows path for native tabs), quoted with `shell_quote` only when it contains a space, followed by a space. Text pastes go to xterm as usual (bracketed paste).
- Data root: the app data dir (M4 adds the folder picker).

- [ ] **Step 1: Failing tests:** `same_image_stored_once`, `goes_under_session_folder`, `rejects_unknown_extension`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS. Running app: paste a screenshot into a WSL tab; Claude reads the typed `/mnt/c/...png` path.
- [ ] **Step 5: Commit** `feat: paste screenshots into terminal tabs`.
