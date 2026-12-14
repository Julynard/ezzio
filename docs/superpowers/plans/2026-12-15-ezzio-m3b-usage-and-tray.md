# Ezzio M3b: Status line, usage, skill banner, tray popover. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ezzio reads each live session's status line (model, context, 5-hour and weekly limits) and shows it: a status bar on terminal tabs, plan usage per account as percentages with "time left at this pace", each session's share, a skill-in-use banner, and a tray popover with the unread list.

**Architecture:** Connect adds a status line wrapper next to the Stop hook (§6): `sh "<dir>/ezzio/ezzio-statusline.sh" '<the user's own command>'` saves the status line JSON to `<dir>/ezzio/statusline/<session>.json` and then runs the user's command with the same input, passing its output through. The core reads those files into usage samples in `ezzio.db`; everything shown is derived from them. The tray popover is a second, frameless window of the same frontend.

**Tech Stack:** as M3a.

**Spec:** `docs/superpowers/specs/2026-12-13-ezzio-design.md` §6 (status line wrapper), §5.2 (status bar, usage side panel), §5.8 v1 (bars, context %, time left at this pace, per-session share, per-project history; "unknown" without `rate_limits`; percentages only), §5.11 (skill-in-use banner, "Skills used"), §5.3 (tray popover). Field names: `docs/notes.md`, "Spike: status line limits".

## Global Constraints

- `settings.json` changes only after the exact change is shown and a backup is written (§6, as M1's Connect). Disconnect restores the user's own status line command exactly.
- The wrapper never changes what the user's status line prints, never fails visibly, and prints nothing when the user had no status line.
- Percentages only; never token counts. Without `rate_limits`, bars say "unknown".
- No network; no tokens spent by Ezzio.
- M4 owns account names and switching: accounts are shown by their 4-character badge and colour; "Use … for new sessions" buttons are not shown yet.
- Work on `main`; ask before pushing; screenshots only with the author's yes.

## Review Focus

1. **User's status line command with quotes, `$`, pipes or `&&`:** wrapping and unwrapping round-trip it byte for byte, and it runs exactly as before. Test: Task 1 `wrap_unwrap_round_trips_hostile_commands`.
2. **No existing status line, or a non-command one:** Connect adds the wrapper with no command to run; Disconnect removes `statusLine` entirely. Test: Task 1 `no_status_line_gets_bare_wrapper_and_is_removed_on_disconnect`.
3. **A status line JSON half-written when read, or from an old Claude Code without `rate_limits`:** skipped or shown as "unknown", never an error. Test: Task 2 `partial_and_old_snapshots`.
4. **The 5-hour window resets mid-session:** session share and pace use only samples from the current window (same `resets_at`). Test: Task 2 `share_ignores_samples_from_an_earlier_window`.
5. **Many sessions writing at once:** each writes only its own file (atomic rename); Ezzio reads by mtime. Test: Task 1 `wrapper_writes_atomically_per_session` (script run in a temp config dir).

---

### Task 1: Status line wrapper and Connect

**Files:** Create `hook/ezzio-statusline.sh`; Modify `crates/ezzio-core/src/hooks.rs`, `crates/ezzio-core/tests/hooks.rs`, `app/src-tauri/src/lib.rs` (connect commands copy both scripts), `app/src-tauri/tauri.conf.json` (resource), `app/src/screens/Connect.tsx` (copy mentions the status line).

**Interfaces:**
- `pub const STATUSLINE_MARKER: &str = "ezzio-statusline.sh"`
- `pub fn wrap_statusline(script_path: &str, original: Option<&str>) -> String` → `sh "<script>"` or `sh "<script>" '<original, single-quoted>'`
- `pub fn unwrap_statusline(command: &str) -> Option<Option<String>>` → None if not ours; `Some(None)` bare wrapper; `Some(Some(original))`.
- `pub fn plan_connect(settings: &Path, hook_command: &str, statusline_script: &str) -> Result<InstallPlan, CoreError>`: the Stop hook (as `plan_install`) plus `statusLine` wrapped (keeps `padding` and other keys); idempotent.
- `plan_uninstall` also unwraps the status line.
- Script: reads stdin; takes `session_id` from it; writes `<dir>/ezzio/statusline/<id>.json` via a temp file and `mv`; then, if `$1` is set, pipes the same input to `sh -c "$1"` and exits with its status; prints nothing of its own.

- [ ] Failing tests: `wrap_unwrap_round_trips_hostile_commands` (`bash ~/sl.sh | tr a b && echo "$X 'y'"`), `connect_wraps_existing_status_line_and_adds_stop_hook`, `connect_is_idempotent`, `no_status_line_gets_bare_wrapper_and_is_removed_on_disconnect`, `disconnect_restores_original_exactly`, `wrapper_writes_atomically_per_session` and `wrapper_passes_output_through` (run `sh hook/ezzio-statusline.sh 'cat'` with `CLAUDE_CONFIG_DIR` set to a temp dir).
- [ ] Implement; `cargo test -p ezzio-core` passes.
- [ ] Running app: Connect shows the combined diff; after Save the author's status line looks the same and `~/.claude/ezzio/statusline/` fills. Disconnect restores it.
- [ ] Commit `feat: status line wrapper in Connect`.

### Task 2: Usage store (core)

**Files:** Create `crates/ezzio-core/src/usage.rs`, `tests/usage.rs`, fixtures `tests/fixtures/statusline/*.json` (made-up values).

**Interfaces:**
- `pub struct Snapshot { session_id, cwd: Option<String>, model: Option<String>, context_pct: Option<u8>, five_hour: Option<Window>, seven_day: Option<Window>, at: DateTime<Utc> }`, `pub struct Window { pct: u8, resets_at: Option<DateTime<Utc>> }`
- `pub fn read_snapshot(path: &Path, at: DateTime<Utc>) -> Option<Snapshot>` (None for unreadable or half-written JSON)
- `Index::record_sample(&self, org: &str, s: &Snapshot)` (table `usage_samples`: org, session_id, at, five_pct, five_reset, week_pct, week_reset; skips a sample equal to the previous one for that session)
- `pub struct AccountUsage { org, five_hour: Option<Window>, seven_day: Option<Window>, as_of: DateTime<Utc>, minutes_left: Option<u32> }`; `Index::account_usage(&self, now) -> Vec<AccountUsage>` (latest sample per org; `minutes_left` from the 5-hour slope over the last 60 minutes of the current window, capped by `resets_at`; None when flat or unknown)
- `Index::session_share(&self, session_id) -> Option<u8>` (5-hour points used during the session, current window only)
- `Index::project_range(&self, project_cwd) -> Option<(u8, u8)>` (25th–75th percentile of past session shares in that folder, at least 3 sessions)
- Scanner: reads `<dir>/ezzio/statusline/*.json` changed since last pass; org from the session's indexed `org_ids` (first); emits `usage-changed`.

- [ ] Failing tests: `reads_full_snapshot`, `partial_and_old_snapshots`, `equal_samples_are_not_repeated`, `account_usage_latest_per_org`, `minutes_left_from_recent_pace`, `share_ignores_samples_from_an_earlier_window`, `project_range_needs_three_sessions`.
- [ ] Implement; pass. Commit `feat(core): usage from status lines`.

### Task 3: Git branch and skill in use (core)

**Interfaces:** `pub fn git_branch(dir: &Path) -> Option<String>` (reads `.git/HEAD`, or a `.git` file's `gitdir:`; detached → short hash); `SessionSummary.current_skill: Option<(String, DateTime<Utc>)>` (the last `Skill` tool call after the last typed prompt, main chain); `SessionSummary.skills_used: Vec<String>` (distinct, in order).

- [ ] Failing tests: `branch_from_head`, `branch_from_worktree_gitdir_file`, `detached_head_shows_short_hash`, `current_skill_is_last_skill_of_this_turn`, `new_prompt_clears_current_skill`, `skills_used_distinct_in_order`. Implement; pass. Commit `feat(core): git branch and skill in use`.

### Task 4: Status bar, usage panel, shares in the window

**Files:** Create `app/src/term/StatusBar.tsx`, `app/src/term/UsagePanel.tsx`, `app/src/usage/format.ts` + `format.test.ts`; Modify `TerminalView.tsx`, `hub/Detail.tsx`, `shell/Header.tsx`, app commands `tab_status(id)`, `account_usage()`, `session_share(id)`.

- Status bar (mockup): folder · branch · model · `ctx N%` · `5h N% · 7d N% · ~1 h 40 min left at this pace` · `skill: name`, then "read from the session's status line"; items with no data are left out.
- Usage panel (right side of a tab, toggled by a "Usage" button and opened by the `/usage` quick command): per account 5-hour and weekly bars, "as of …", near-limit note at ≥ 80% ("<badge> is near its 5-hour limit (88%)."), "This session": context bar, "~N% of 5h so far", pace sentence. "unknown" without data.
- Hub detail: "used ~N% of a 5-hour window" and, when known, "sessions here usually use A–B%". Header: "Used today" per account as % of week (weekly points gained since local midnight).
- `format.ts`: `minutesText(m)` ("1 h 40 min", "25 min"), `asOfText(at, now)` ("just now", "3 min ago", "3 h ago"), `barTone(pct)` (ok < 60, warn < 80, hot ≥ 80).

- [ ] Failing vitest for format.ts; implement; build; commit `feat(ui): status bar and plan usage`.

### Task 5: Skill banner and "Skills used"

- Terminal: banner "Using skill · <name> · started N min ago" while the tab's session has `current_skill`; hub detail "Skills used: a, b" (mono chips).
- [ ] Vitest for `skillBanner(current, now)` text; implement; commit `feat(ui): skill in use banner`.

### Task 6: Tray popover

**Files:** Create `app/src/tray/Popover.tsx`; Modify `app/src-tauri/src/tray.rs` (left click opens the popover window `tray`, positioned above the tray icon, hidden on blur), `tauri.conf.json` (window `tray`: 360×480, no decorations, skip taskbar, always on top, hidden), `app/src/main.tsx` (route by window label).

- Popover (mockup `Tray.dc.html`): numbered unread list ("1 · Next steps is done", Mark read, click opens it in Ezzio: its tab if open, else the hub), running sessions, pinned sessions, 5-hour bars per account, Open Ezzio, Mark all read. Right-click menu stays.
- [ ] Vitest for `popoverSections(unread, sessions)` (numbering, running/pinned lists without duplicates); implement; running-app check by the author; commit `feat: tray popover`.
